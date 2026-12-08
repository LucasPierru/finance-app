<svelte:options runes={true} />

<script module lang="ts">
  import type { PagedTransactionsResult, TransactionSummary } from "@finance-app/shared-types";
  import { getMonthKey } from "#lib/utils/date.ts";

  type CachedPage = { pagedTransactions: PagedTransactionsResult; txSummary: TransactionSummary };
  const txCache = new Map<string, CachedPage>();

  function makeCacheKey(f: {
    month: string; page: number; flow: string; search: string;
    minAmount: string; maxAmount: string; categoryId: string; subCategoryId: string;
    counted: string; sortBy: string; sortDir: string;
  }): string {
    return `${f.month}|${f.page}|${f.flow}|${f.search}|${f.minAmount}|${f.maxAmount}|${f.categoryId}|${f.subCategoryId}|${f.counted}|${f.sortBy}|${f.sortDir}`;
  }

  export function clearTransactionCache() {
    txCache.clear();
  }
</script>

<script lang="ts">
  import { ChevronDown } from "lucide-svelte";
  import PickerSheet from "#lib/components/shell/PickerSheet.svelte";
  import { page } from "$app/state";
  import { goto, refreshAll } from "$app/navigation";
  import { onMount } from "svelte";
  import EntryFormCard from "#lib/components/EntryFormCard.svelte";
  import FinanceListCard from "#lib/components/FinanceListCard.svelte";
  import BankEntriesPanel from "#lib/components/transactions/BankEntriesPanel.svelte";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { createTransactionRequest } from "#lib/stores/ui.ts";
  import { notify } from "#lib/stores/notifications.ts";
  import { httpPostPlaidSync } from "#lib/requests/plaid.ts";
  import type { BankConnectionState, BankTransaction } from "@finance-app/shared-types";
  import {
    emptyBankState,
    emptyFinanceState,
    getEffectiveFinanceView,
    categorizeBankTransaction,
    type CategorizedBankTransaction,
  } from "#lib/utils/finance-view.ts";

  type TransactionsViewMode = "transactions" | "uncategorized" | "recurring";

  let viewMode = $state<TransactionsViewMode>("transactions");
  const financeState = $derived(page.data.initialFinanceState ?? emptyFinanceState);
  let bankState = $state<BankConnectionState>(page.data.initialBankState ?? emptyBankState);
  const allCategories = $derived(page.data.allCategories ?? []);
  const financeView = $derived(getEffectiveFinanceView(financeState, bankState, allCategories));
  const bankIsSynced = $derived(Boolean(bankState.connected && bankState.lastSyncAt));
  const bankHasSyncedData = $derived(
    Boolean(
      bankState.connected &&
        bankState.lastSyncAt &&
        (bankState.accounts.length > 0 || bankState.recentTransactions.length > 0),
    ),
  );

  const filters = $derived(
    page.data.filters ?? { month: "", page: 1, flow: "", search: "", minAmount: "", maxAmount: "", categoryId: "", subCategoryId: "", counted: "", sortBy: "", sortDir: "" },
  );
  let pagedTransactions = $state<PagedTransactionsResult | null>(page.data.pagedTransactions ?? null);
  let txSummary = $state<TransactionSummary | null>(page.data.txSummary ?? null);

  // Sync from server load results; cache past-month pages so revisiting them is instant.
  $effect(() => {
    const serverTx = page.data.pagedTransactions;
    const serverSummary = page.data.txSummary;
    const serverFilters = page.data.filters;
    if (!serverTx || !serverSummary || !serverFilters) return;
    pagedTransactions = serverTx;
    txSummary = serverSummary;
    if (serverFilters.month && serverFilters.month < getMonthKey(new Date())) {
      txCache.set(makeCacheKey(serverFilters), { pagedTransactions: serverTx, txSummary: serverSummary });
    }
  });

  const categorizedPagedTransactions = $derived(
    (pagedTransactions?.transactions ?? [] as BankTransaction[]).map((tx) =>
      categorizeBankTransaction(tx, allCategories),
    ),
  );

  function navigate(patch: Record<string, string | number>) {
    const params = new URLSearchParams(page.url.search);
    for (const [key, value] of Object.entries(patch)) {
      if (value === "" || value === null || value === undefined) {
        params.delete(key);
      } else {
        params.set(key, String(value));
      }
    }
    if (!("page" in patch)) params.set("page", "1");

    const targetMonth = params.get("month") || getMonthKey(new Date());
    if (targetMonth < getMonthKey(new Date())) {
      const key = makeCacheKey({
        month: targetMonth,
        page: Number(params.get("page") || 1),
        flow: params.get("flow") || "",
        search: params.get("search") || "",
        minAmount: params.get("minAmount") || "",
        maxAmount: params.get("maxAmount") || "",
        categoryId: params.get("categoryId") || "",
        subCategoryId: params.get("subCategoryId") || "",
        counted: params.get("counted") || "",
        sortBy: params.get("sortBy") || "",
        sortDir: params.get("sortDir") || "",
      });
      const cached = txCache.get(key);
      if (cached) {
        pagedTransactions = cached.pagedTransactions;
        txSummary = cached.txSummary;
      }
    }

    goto(`?${params}`, { reset: false });
  }

  const monthTitle = $derived.by(() => {
    const [y, m] = (filters.month || getMonthKey(new Date())).split("-").map(Number);
    return new Date(y, m - 1, 1).toLocaleDateString("en-CA", { month: "long", year: "numeric" });
  });
  const uncategorizedCount = $derived<number>(txSummary?.uncategorizedCount ?? 0);
  const hasFilters = $derived(Boolean(filters.search || filters.flow || filters.minAmount || filters.maxAmount || filters.categoryId || filters.counted));

  function handleMonthChange(month: string) {
    navigate({ month });
  }

  function handlePageChange(newPage: number) {
    navigate({ page: newPage });
  }

  let searchInput = $state("");
  // Keep search input in sync with URL (e.g. back/forward navigation)
  $effect(() => {
    searchInput = filters.search;
  });
  let searchDebounce: ReturnType<typeof setTimeout> | null = null;

  function handleSearchInput(value: string) {
    searchInput = value;
    if (searchDebounce) clearTimeout(searchDebounce);
    searchDebounce = setTimeout(() => navigate({ search: value }), 400);
  }

  async function syncBankData() {
    txCache.clear();
    const payload = await httpPostPlaidSync();
    bankState = {
      ...bankState,
      connected: true,
      institutionName: payload.institutionName,
      lastSyncAt: payload.lastSyncAt,
      accounts: payload.accounts,
      recentTransactions: payload.recentTransactions,
    };
    await refreshAll();
  }

  let syncing = $state(false);
  async function handleSync() {
    syncing = true;
    try {
      await syncBankData();
    } catch (error) {
      notify(error instanceof Error ? error.message : "The bank sync failed.");
    } finally {
      syncing = false;
    }
  }

  function handleTransactionUpdated(_updated: { transactionId: string }) {
    // Trigger a page reload to re-fetch paged transactions with the new category
    goto(page.url.href, { replace: true, refreshAll: true });
  }

  function handleTransactionDeleted(_transactionId: string) {
    goto(page.url.href, { replace: true, refreshAll: true });
  }

  function handleTransactionCreated() {
    goto(page.url.href, { replace: true, refreshAll: true });
  }

  // The last two years, for the phone's month sheet.
  let monthSheetOpen = $state(false);
  const phoneMonths = Array.from({ length: 25 }, (_, i) => {
    const now = new Date();
    const d = new Date(now.getFullYear(), now.getMonth() - i, 1);
    return {
      value: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`,
      label: d.toLocaleDateString("en-CA", { month: "short", year: "numeric" }),
      note: i === 0 ? "This month" : undefined,
    };
  });

  onMount(() => {
    searchInput = filters.search;
  });

  $effect(() => {
    const view = page.url.searchParams.get("view");
    const resolved: TransactionsViewMode = view === "recurring" || view === "uncategorized" ? view : "transactions";
    if (viewMode !== resolved) viewMode = resolved;
  });
</script>

<div class="animate-fade-up">
  <header class="mb-[18px] flex items-center justify-between gap-4 md:flex-wrap md:items-end">
    <div>
      <h1 class="font-display text-[28px] leading-[1.1] font-semibold tracking-[-0.02em] md:text-[32px]">
        <span class="md:hidden">Activity</span><span class="max-md:hidden">Transactions</span>
      </h1>
      <p class="text-sm text-subtle max-md:hidden">
        {[
          monthTitle,
          pagedTransactions && viewMode === "transactions" && !hasFilters ? `${pagedTransactions.total} transaction${pagedTransactions.total === 1 ? "" : "s"}` : "",
          uncategorizedCount > 0 ? `${uncategorizedCount} without a category` : "",
        ].filter(Boolean).join(" · ")}
      </p>
    </div>
    <div class="flex items-center gap-2.5 md:flex-wrap">
      <!-- Phones: the month here (the filter row has no room for it); sync is pull-to-refresh. -->
      <button type="button" onclick={() => (monthSheetOpen = true)} class="flex h-11 items-center gap-1 px-1 text-sm text-subtle md:hidden">
        {phoneMonths.find((m) => m.value === (filters.month || getMonthKey(new Date())))?.label ?? filters.month}
        <ChevronDown class="h-4 w-4" aria-hidden="true" />
        <span class="sr-only">, change month</span>
      </button>
      {#if bankState.connected}
        <Button variant="outline" size="lg" onclick={handleSync} disabled={syncing} class="max-md:hidden">{syncing ? "Syncing…" : "Sync now"}</Button>
      {/if}
      <Button size="lg" onclick={() => createTransactionRequest.update((n) => n + 1)} aria-label="Add transaction" class="max-md:h-11 max-md:w-11 max-md:rounded-full max-md:p-0">
        <span aria-hidden="true" class="text-2xl leading-none md:hidden">+</span><span class="max-md:hidden">Add transaction</span>
      </Button>
    </div>
  </header>

  <PickerSheet bind:open={monthSheetOpen} title="Month" options={phoneMonths} value={filters.month || getMonthKey(new Date())} onselect={handleMonthChange} />

  <BankEntriesPanel
    connected={bankState.connected}
    synced={bankIsSynced}
    hasSyncedData={bankHasSyncedData}
    mode={viewMode}
    selectedMonthLabel={filters.month}
    transactions={categorizedPagedTransactions}
    recurringEntries={financeView.recurringBankEntries}
    categories={allCategories}
    serverPage={pagedTransactions?.page ?? 1}
    serverTotalPages={pagedTransactions?.totalPages ?? 1}
    serverTotal={pagedTransactions?.total ?? 0}
    totalIncome={txSummary?.totalIncome ?? 0}
    totalExpenses={txSummary?.totalExpenses ?? 0}
    transferCount={txSummary?.transferCount ?? 0}
    {uncategorizedCount}
    accounts={bankState.accounts}
    month={filters.month}
    onMonthChange={handleMonthChange}
    filters={{ flow: filters.flow, search: searchInput, minAmount: filters.minAmount, maxAmount: filters.maxAmount, categoryId: filters.categoryId, subCategoryId: filters.subCategoryId, counted: filters.counted ?? "", sortBy: filters.sortBy, sortDir: filters.sortDir }}
    onModeChange={(next) => {
      viewMode = next;
      goto(`?${new URLSearchParams({ ...Object.fromEntries(page.url.searchParams), view: next })}`, {
        replace: false,
      });
    }}
    onPageChange={handlePageChange}
    onFilterChange={(patch) => navigate(patch)}
    onSearchInput={handleSearchInput}
    onTransactionCreated={handleTransactionCreated}
    onTransactionUpdated={handleTransactionUpdated}
    onTransactionDeleted={handleTransactionDeleted}
  />

  {#if !bankState.connected}
    <section class="mt-6 rounded-[10px] border border-line bg-panel p-5" aria-labelledby="manual-title">
      <h2 id="manual-title" class="font-display text-lg font-semibold">Regular income and expenses</h2>
      <p class="mt-1 text-sm text-subtle">Without a bank, enter what comes in and goes out each month. Budgets and projections use these.</p>
      <div class="mt-4 space-y-4">
        <EntryFormCard variant="income" />
        <EntryFormCard variant="expense" />
        <div class="grid grid-cols-1 gap-4 xl:grid-cols-2">
          <FinanceListCard variant="income" />
          <FinanceListCard variant="expense" />
        </div>
      </div>
    </section>
  {/if}
</div>
