<svelte:options runes={true} />

<script lang="ts">
  import { onMount } from "svelte";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { Label } from "#lib/components/ui/label/index.ts";
  import { Select, SelectContent, SelectItem, SelectTrigger } from "#lib/components/ui/select/index.ts";
  import { Search, X, ArrowUpDown, ArrowUp, ArrowDown, ChevronDown, Calendar as CalendarIcon } from "lucide-svelte";
  import CategorySelect from "#lib/components/CategorySelect.svelte";
  import * as Dialog from "#lib/components/ui/dialog/index.js";
  import * as Drawer from "#lib/components/ui/drawer/index.ts";
  import { Checkbox } from "#lib/components/ui/checkbox/index.ts";
  import * as Popover from "#lib/components/ui/popover/index.ts";
  import { Calendar as CalendarPicker } from "#lib/components/ui/calendar/index.ts";
  import { parseDate, type DateValue } from "@internationalized/date";
  import { httpPostManualTransaction, httpPatchTransaction, httpDeleteTransaction } from "#lib/requests/transactions.ts";
  import type { BankAccount, FinanceCategory } from "@finance-app/shared-types";
  import { createTransactionRequest, get } from "#lib/stores/ui.ts";
  import { formatFlowAmount, formatMoney } from "#lib/utils/money.ts";
  import { getMonthKey } from "#lib/utils/date.ts";
  import DeleteModal from "#lib/components/DeleteModal.svelte";

  type Mode = "transactions" | "uncategorized" | "recurring";

  interface TransactionItem {
    transactionId: string;
    accountId?: string;
    merchantKey?: string;
    date: string;
    name: string;
    merchantName: string | null;
    resolvedCategory: string;
    resolvedCategoryId: string | null;
    pending: boolean;
    flow: "income" | "expense";
    amount: number;
    isoCurrencyCode: string | null;
    categoryId: string | null;
    subCategoryId?: string | null;
    subCategoryName?: string | null;
    isTransfer?: boolean;
    isInternal?: boolean;
  }

  interface RecurringEntry {
    merchantKey: string;
    displayName: string;
    flow: "income" | "expense";
    resolvedCategory: string;
    cadence: string;
    averageAmount: number;
    occurrences: number;
    lastSeenDate: string;
  }

  interface ActiveFilters {
    flow: string;
    search: string;
    minAmount: string;
    maxAmount: string;
    categoryId: string;
    subCategoryId: string;
    /** "true": only transactions counted in the totals; "false": only the ones left out. */
    counted: string;
    sortBy: string;
    sortDir: string;
  }

  let {
    connected,
    synced,
    hasSyncedData,
    mode,
    selectedMonthLabel,
    transactions,
    recurringEntries,
    categories = [],
    serverPage = 1,
    serverTotalPages = 1,
    serverTotal = 0,
    filters = { flow: "", search: "", minAmount: "", maxAmount: "", categoryId: "", subCategoryId: "", counted: "", sortBy: "", sortDir: "" },
    totalIncome = 0,
    totalExpenses = 0,
    transferCount = 0,
    uncategorizedCount = 0,
    pageSize = 20,
    accounts = [],
    month,
    onMonthChange,
    onModeChange,
    onPageChange,
    onFilterChange,
    onSearchInput,
    onTransactionCreated,
    onTransactionUpdated,
    onTransactionDeleted,
  }: {
    connected: boolean;
    synced: boolean;
    hasSyncedData: boolean;
    mode: Mode;
    selectedMonthLabel: string;
    transactions: TransactionItem[];
    recurringEntries: RecurringEntry[];
    categories?: FinanceCategory[];
    serverPage?: number;
    serverTotalPages?: number;
    serverTotal?: number;
    filters?: ActiveFilters;
    totalIncome?: number;
    totalExpenses?: number;
    transferCount?: number;
    /** Counted transactions without a category this month, for the tab's count. */
    uncategorizedCount?: number;
    pageSize?: number;
    /** The bank accounts, to name each transaction's account. */
    accounts?: BankAccount[];
    /** `YYYY-MM` */
    month: string;
    onMonthChange: (month: string) => void;
    onModeChange: (value: Mode) => void;
    onPageChange?: (page: number) => void;
    onFilterChange?: (patch: Record<string, string>) => void;
    onSearchInput?: (value: string) => void;
    onTransactionCreated?: () => void;
    onTransactionUpdated?: (tx: TransactionItem) => void;
    onTransactionDeleted?: (transactionId: string) => void;
  } = $props();

  let isMobile = $state(false);
  onMount(() => {
    const mq = window.matchMedia("(max-width: 767px)");
    isMobile = mq.matches;
    const fn = (e: MediaQueryListEvent) => (isMobile = e.matches);
    mq.addEventListener("change", fn);
    return () => mq.removeEventListener("change", fn);
  });


  // Client-side pagination only used for recurring entries
  let recurringPage = $state(1);
  const recurringPageSize = 12;
  const recurringTotalPages = $derived(Math.max(1, Math.ceil(recurringEntries.length / recurringPageSize)));
  const pagedRecurringEntries = $derived.by(() => {
    const start = (recurringPage - 1) * recurringPageSize;
    return recurringEntries.slice(start, start + recurringPageSize);
  });

  $effect(() => {
    if (recurringPage > recurringTotalPages) recurringPage = 1;
  });

  function switchMode(next: Mode) {
    onModeChange(next);
    recurringPage = 1;
  }

  const activeFilterCount = $derived(
    [filters.flow, filters.search, filters.minAmount, filters.maxAmount, filters.categoryId, filters.subCategoryId, filters.counted].filter(Boolean).length,
  );
  const hasActiveFilters = $derived(activeFilterCount > 0);

  // ── Filters: month, category, amount and "counted in totals", each its own dropdown ──
  const countedLabels: Record<string, string> = {
    "": "Counted in totals",
    true: "Counted only",
    false: "Left out only",
  };

  const months = $derived.by(() => {
    const now = new Date();
    return Array.from({ length: 25 }, (_, i) => {
      const d = new Date(now.getFullYear(), now.getMonth() - i, 1);
      return { key: getMonthKey(d), label: d.toLocaleDateString("en-CA", { month: "short", year: "numeric" }) };
    });
  });
  const monthLabel = (key: string) => months.find((m) => m.key === key)?.label ?? key;

  const filterCategory = $derived(categories.find((c) => c.id === filters.categoryId));
  const categoryFilterLabel = $derived(
    filterCategory
      ? `${filterCategory.name}${filters.subCategoryId ? ` › ${filterCategory.subCategories.find((sc) => sc.id === filters.subCategoryId)?.name ?? ""}` : ""}`
      : "Category",
  );

  let amountOpen = $state(false);
  let draftMinAmount = $state("");
  let draftMaxAmount = $state("");
  $effect(() => {
    if (amountOpen) {
      draftMinAmount = filters.minAmount;
      draftMaxAmount = filters.maxAmount;
    }
  });
  const amountLabel = $derived(
    filters.minAmount && filters.maxAmount
      ? `${filters.minAmount}–${filters.maxAmount}`
      : filters.minAmount
        ? `${filters.minAmount} or more`
        : filters.maxAmount
          ? `Up to ${filters.maxAmount}`
          : "Amount",
  );
  function applyAmount() {
    onFilterChange?.({ minAmount: draftMinAmount, maxAmount: draftMaxAmount });
    amountOpen = false;
  }

  // Phones show the filters behind a "Filters" chip.
  let filtersOpen = $state(false);

  function clearFilters() {
    onFilterChange?.({ search: "", flow: "", minAmount: "", maxAmount: "", categoryId: "", subCategoryId: "", counted: "" });
  }

  // ── Create manual transaction modal ──────────────────────────────────────
  let createModalOpen = $state(false);

  // Open modal when the layout's floating button fires a request
  let _seenRequest = get(createTransactionRequest);
  $effect(() => {
    const req = $createTransactionRequest;
    if (req !== _seenRequest) {
      _seenRequest = req;
      openCreateModal();
    }
  });

  let createName = $state("");
  let createDate = $state("");
  let createDateValue = $state<DateValue | undefined>(undefined);
  let datePickerOpen = $state(false);
  let createAmount = $state("");
  let createFlow = $state<"income" | "expense">("expense");
  let createCategoryId = $state("");
  let createSubCategoryId = $state("");
  let createSelectedValue = $state("");
  let createSaving = $state(false);

  const createFlowCategories = $derived(categories.filter((c) => c.type === createFlow));

  $effect(() => {
    if (createDateValue) {
      const newDate = `${createDateValue.year}-${String(createDateValue.month).padStart(2, "0")}-${String(createDateValue.day).padStart(2, "0")}`;
      if (newDate !== createDate) {
        createDate = newDate;
        datePickerOpen = false;
      }
    }
  });

  function formatDateDisplay(dateStr: string): string {
    if (!dateStr) return "Pick a date";
    const [year, month, day] = dateStr.split("-").map(Number);
    return new Intl.DateTimeFormat("en-US", { month: "short", day: "numeric", year: "numeric" }).format(new Date(year, month - 1, day));
  }

  function openCreateModal() {
    createName = "";
    const todayStr = new Date().toISOString().slice(0, 10);
    createDate = todayStr;
    createDateValue = parseDate(todayStr);
    datePickerOpen = false;
    createAmount = "";
    createFlow = "expense";
    createCategoryId = "";
    createSubCategoryId = "";
    createSelectedValue = "";
    createModalOpen = true;
  }

  function handleCreateCategorySelect(value: string) {
    createSelectedValue = value;
    if (!value) { createCategoryId = ""; createSubCategoryId = ""; return; }
    let foundParent: string | null = null;
    for (const cat of categories) {
      if (cat.subCategories.some((s) => s.id === value)) { foundParent = cat.id; break; }
    }
    if (foundParent) { createCategoryId = foundParent; createSubCategoryId = value; }
    else { createCategoryId = value; createSubCategoryId = ""; }
  }

  async function saveCreate() {
    const trimmedName = createName.trim();
    const parsedAmount = parseFloat(createAmount);
    if (!trimmedName || !createDate || Number.isNaN(parsedAmount) || parsedAmount <= 0) return;
    createSaving = true;
    try {
      await httpPostManualTransaction({
        name: trimmedName,
        date: createDate,
        amount: parsedAmount,
        flow: createFlow,
        categoryId: createCategoryId || null,
        subCategoryId: createSubCategoryId || null,
      });
      createModalOpen = false;
      onTransactionCreated?.();
    } finally {
      createSaving = false;
    }
  }

  // ── Sorting ───────────────────────────────────────────────────────────────
  function handleSort(col: string) {
    if (filters.sortBy === col) {
      if (filters.sortDir === "desc") {
        onFilterChange?.({ sortBy: col, sortDir: "asc" });
      } else {
        onFilterChange?.({ sortBy: "", sortDir: "" });
      }
    } else {
      onFilterChange?.({ sortBy: col, sortDir: "desc" });
    }
  }

  // ── Edit / Delete modal state ─────────────────────────────────────────────
  let modalTx = $state<TransactionItem | null>(null);
  let modalMode = $state<"edit" | null>(null);
  let editCategoryId = $state("");
  let editSubCategoryId = $state("");
  let editFlow = $state<"income" | "expense">("expense");
  let editIsInternal = $state(false);
  let editSaving = $state(false);
  let applyToSimilar = $state(false);

  let deleteTx = $state<TransactionItem | null>(null);
  let deleteModalOpen = $state(false);
  let deleteLoading = $state(false);

  const editFlowCategories = $derived(categories.filter((c) => c.type === editFlow));

  let editSelectedValue = $state("");

  function handleCategorySelect(value: string) {
    editSelectedValue = value;
    if (!value) {
      editCategoryId = "";
      editSubCategoryId = "";
      return;
    }
    let foundParent: string | null = null;
    for (const cat of categories) {
      if (cat.subCategories.some((s) => s.id === value)) {
        foundParent = cat.id;
        break;
      }
    }
    if (foundParent) {
      editCategoryId = foundParent;
      editSubCategoryId = value;
    } else {
      editCategoryId = value;
      editSubCategoryId = "";
    }
  }

  function openEditModal(tx: TransactionItem) {
    modalTx = tx;
    modalMode = "edit";
    editCategoryId = tx.categoryId ?? tx.resolvedCategoryId ?? "";
    editSubCategoryId = tx.subCategoryId ?? "";
    editSelectedValue = tx.subCategoryId ?? tx.categoryId ?? tx.resolvedCategoryId ?? "";
    editFlow = tx.flow;
    editIsInternal = tx.isInternal ?? false;
    applyToSimilar = false;
    showAllCategories = false;
  }

  function openDeleteModal(tx: TransactionItem) {
    deleteTx = tx;
    deleteModalOpen = true;
  }

  // ── Display helpers ───────────────────────────────────────────────────────
  const shortDate = (iso: string) =>
    new Date(`${iso}T12:00:00`).toLocaleDateString("en-CA", { month: "short", day: "numeric" });
  const longDate = (iso: string) =>
    new Date(`${iso}T12:00:00`).toLocaleDateString("en-CA", { weekday: "long", month: "long", day: "numeric", year: "numeric" });
  const leftOut = (tx: TransactionItem) => Boolean(tx.isTransfer || tx.isInternal);
  // Same rule as the server's count: counted, and no category saved.
  const needsCategory = (tx: TransactionItem) => !leftOut(tx) && !tx.categoryId;
  const categoryText = (tx: TransactionItem) =>
    tx.isInternal
      ? "Internal, not counted"
      : tx.isTransfer
        ? "Transfer, not counted"
        : `${tx.resolvedCategory}${tx.subCategoryName ? ` › ${tx.subCategoryName}` : ""}`;
  const accountNames = $derived(new Map(accounts.map((a) => [a.accountId, `${a.name}${a.mask ? ` ..${a.mask}` : ""}`])));
  const accountName = (tx: TransactionItem) => (tx.accountId ? accountNames.get(tx.accountId) : undefined) ?? "";
  const firstShown = $derived((serverPage - 1) * pageSize + 1);
  const lastShown = $derived(Math.min(serverPage * pageSize, serverTotal));
  const listMode = $derived(mode !== "recurring");

  // Category chips in the edit panel: the chosen one, then the ones used most on this page.
  let showAllCategories = $state(false);
  const suggestedCategories = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const tx of transactions) {
      const id = tx.categoryId;
      if (id && tx.flow === editFlow) counts.set(id, (counts.get(id) ?? 0) + 1);
    }
    const ranked = editFlowCategories
      .filter((c) => c.id !== editCategoryId)
      .sort((a, b) => (counts.get(b.id) ?? 0) - (counts.get(a.id) ?? 0));
    const chosen = editFlowCategories.find((c) => c.id === editCategoryId);
    return [...(chosen ? [chosen] : []), ...ranked].slice(0, 4);
  });
  const editSubCategories = $derived(categories.find((c) => c.id === editCategoryId)?.subCategories ?? []);
  function pickCategory(id: string) {
    editCategoryId = id;
    editSubCategoryId = "";
    editSelectedValue = id;
  }
  // Same merchant on this page, for the "similar" note.
  const similarOnPage = $derived(
    modalTx?.merchantKey
      ? transactions.filter((t) => t.merchantKey === modalTx?.merchantKey && t.transactionId !== modalTx?.transactionId)
      : [],
  );

  function closeModal() {
    modalTx = null;
    modalMode = null;
  }

  // Sorting through "Needs a category": after a save, the next one opens (skipping the same
  // merchant when the change was applied to similar ones).
  const sorting = $derived(mode === "uncategorized");
  function nextToSort(current: TransactionItem): TransactionItem | null {
    const index = transactions.findIndex((t) => t.transactionId === current.transactionId);
    const sameMerchant = (t: TransactionItem) => applyToSimilar && current.merchantKey && t.merchantKey === current.merchantKey;
    return [...transactions.slice(index + 1), ...transactions.slice(0, Math.max(index, 0))].find(
      (t) => t.transactionId !== current.transactionId && needsCategory(t) && !sameMerchant(t),
    ) ?? null;
  }

  async function saveEdit() {
    if (!modalTx) return;
    const next = sorting ? nextToSort(modalTx) : null;
    editSaving = true;
    try {
      const updated = await httpPatchTransaction<TransactionItem>(modalTx.transactionId, {
        categoryId: editCategoryId || null,
        subCategoryId: editSubCategoryId || null,
        flow: editFlow,
        isInternal: editIsInternal,
        applyToSimilar,
      });
      onTransactionUpdated?.(updated);
      closeModal();
      if (next) openEditModal(next);
    } finally {
      editSaving = false;
    }
  }

  async function confirmDelete() {
    if (!deleteTx) return;
    deleteLoading = true;
    try {
      await httpDeleteTransaction(deleteTx.transactionId);
      const id = deleteTx.transactionId;
      deleteTx = null;
      if (modalTx?.transactionId === id) closeModal();
      onTransactionDeleted?.(id);
    } finally {
      deleteLoading = false;
    }
  }
</script>


{#snippet sortButton(col: string, label: string, alignEnd = false)}
  <button
    type="button"
    class="inline-flex items-center gap-1 font-medium hover:text-ink {alignEnd ? 'ml-auto' : ''}"
    onclick={() => handleSort(col)}
    aria-label="Sort by {label.toLowerCase()}"
  >
    {label}
    {#if filters.sortBy === col}
      {#if filters.sortDir === "asc"}<ArrowUp class="h-3.5 w-3.5" />{:else}<ArrowDown class="h-3.5 w-3.5" />{/if}
    {:else}
      <ArrowUpDown class="h-3.5 w-3.5 opacity-40" />
    {/if}
  </button>
{/snippet}

{#snippet chip(label: string, active: boolean)}
  <span class="inline-flex h-11 items-center gap-2 rounded-md border border-control bg-panel px-3.5 text-sm whitespace-nowrap {active ? 'font-semibold' : ''}">
    {label}<ChevronDown class="h-4 w-4 text-subtle" />
  </span>
{/snippet}

<!-- Tabs, search and filters -->
<div class="flex flex-wrap items-center gap-2.5">
  <!-- Phones: one row of chips; the filters open below it. -->
  <div class="-mx-4 flex w-[calc(100%+2rem)] gap-2 overflow-x-auto px-4 text-sm md:hidden" role="tablist" aria-label="View">
    {#each [{ id: "uncategorized", label: "To sort" }, { id: "transactions", label: "All" }, { id: "recurring", label: "Recurring" }] as tab (tab.id)}
      {#if tab.id !== "uncategorized" || uncategorizedCount > 0 || mode === "uncategorized"}
        <button
          type="button"
          role="tab"
          aria-selected={mode === tab.id}
          onclick={() => switchMode(tab.id as Mode)}
          class="h-10 shrink-0 rounded-full px-3.5 whitespace-nowrap {mode === tab.id ? 'bg-ink font-medium text-canvas' : 'border border-control bg-panel text-ink'}"
        >
          {tab.label}{#if tab.id === "uncategorized" && uncategorizedCount > 0}<span class="tabular ml-1">{uncategorizedCount}</span>{/if}
        </button>
      {/if}
    {/each}
    {#if listMode}
      <button
        type="button"
        onclick={() => (filtersOpen = !filtersOpen)}
        aria-expanded={filtersOpen}
        class="h-10 shrink-0 rounded-full border px-3.5 whitespace-nowrap {filtersOpen ? 'border-ink bg-panel-2 font-medium' : 'border-control bg-panel'}"
      >
        Filters{#if activeFilterCount > 0}<span class="tabular ml-1 font-semibold">{activeFilterCount}</span>{/if}
      </button>
    {/if}
  </div>

  <div class="inline-flex rounded-lg border border-line bg-panel-2 p-[3px] text-sm max-md:hidden" role="tablist" aria-label="View">
    {#each [{ id: "transactions", label: "All" }, { id: "uncategorized", label: "Needs a category" }, { id: "recurring", label: "Recurring" }] as tab (tab.id)}
      <button
        type="button"
        role="tab"
        aria-selected={mode === tab.id}
        onclick={() => switchMode(tab.id as Mode)}
        class="rounded-md px-3.5 py-[7px] {mode === tab.id ? 'bg-panel font-semibold text-ink shadow-[0_1px_0_var(--color-line)]' : tab.id === 'recurring' ? 'text-subtle hover:text-ink' : 'text-ink'}"
      >
        {tab.label}
        {#if tab.id === "uncategorized" && uncategorizedCount > 0}
          <b class="tabular ml-0.5 text-signal-text">{uncategorizedCount}</b>
        {:else if tab.id === "recurring" && recurringEntries.length > 0}
          <span class="tabular ml-0.5">{recurringEntries.length}</span>
        {/if}
      </button>
    {/each}
  </div>

  {#if listMode}
  <div class="flex w-full flex-wrap items-center gap-2.5 md:contents {filtersOpen ? '' : 'max-md:hidden'}">
    <label class="flex h-11 min-w-0 flex-[1_1_240px] items-center gap-2 rounded-md border border-control bg-panel px-3">
      <span class="sr-only">Search transactions</span>
      <Search class="h-4 w-4 shrink-0 text-subtle" />
      <input
        class="h-full w-full border-0 bg-transparent p-0 text-base text-ink shadow-none outline-none placeholder:text-subtle focus:ring-0"
        placeholder="Search name or merchant"
        value={filters.search}
        oninput={(e) => onSearchInput?.((e.currentTarget as HTMLInputElement).value)}
      />
    </label>

    <Select type="single" value={month} onValueChange={(v) => v && onMonthChange(v)}>
      <SelectTrigger aria-label="Month" class="!h-11 w-auto gap-2 border-control px-3.5 text-sm max-md:hidden">{monthLabel(month)}</SelectTrigger>
      <SelectContent class="max-h-72">
        {#each months as m (m.key)}<SelectItem value={m.key} label={m.label} />{/each}
      </SelectContent>
    </Select>

    <Select type="single" value={filters.subCategoryId || filters.categoryId} onValueChange={(v) => {
      const parent = categories.find((c) => c.subCategories.some((sc) => sc.id === v));
      onFilterChange?.(parent ? { categoryId: parent.id, subCategoryId: v } : { categoryId: v, subCategoryId: "" });
    }}>
      <SelectTrigger aria-label="Category" class="!h-11 w-auto max-w-56 gap-2 border-control px-3.5 text-sm {filters.categoryId ? 'font-semibold' : ''}"><span class="truncate">{categoryFilterLabel}</span></SelectTrigger>
      <SelectContent class="max-h-80">
        <SelectItem value="" label="All categories" />
        {#each categories as cat (cat.id)}
          <SelectItem value={cat.id} label={cat.name} />
          {#each cat.subCategories as sub (sub.id)}<SelectItem value={sub.id} label={`${cat.name} › ${sub.name}`} class="pl-6" />{/each}
        {/each}
      </SelectContent>
    </Select>

    <Popover.Root bind:open={amountOpen}>
      <Popover.Trigger aria-label="Amount">{@render chip(amountLabel, Boolean(filters.minAmount || filters.maxAmount))}</Popover.Trigger>
      <Popover.Content align="start" class="w-72">
        <form class="flex flex-col gap-3" onsubmit={(e) => { e.preventDefault(); applyAmount(); }}>
          <div class="grid grid-cols-2 gap-3">
            <div class="flex flex-col gap-1.5"><Label for="f-min">From</Label><Input id="f-min" type="number" min="0" placeholder="0" bind:value={draftMinAmount} /></div>
            <div class="flex flex-col gap-1.5"><Label for="f-max">To</Label><Input id="f-max" type="number" min="0" placeholder="No limit" bind:value={draftMaxAmount} /></div>
          </div>
          <div class="flex justify-end gap-2">
            <Button type="button" variant="ghost" size="sm" onclick={() => { draftMinAmount = ""; draftMaxAmount = ""; applyAmount(); }}>Clear</Button>
            <Button type="submit" size="sm">Apply</Button>
          </div>
        </form>
      </Popover.Content>
    </Popover.Root>

    <Select type="single" value={filters.counted} onValueChange={(v) => onFilterChange?.({ counted: v })}>
      <SelectTrigger aria-label="Counted in totals" class="!h-11 w-auto gap-2 border-control px-3.5 text-sm {filters.counted ? 'font-semibold' : ''}">{countedLabels[filters.counted] ?? countedLabels[""]}</SelectTrigger>
      <SelectContent>
        <SelectItem value="" label="Everything" />
        <SelectItem value="true" label="Counted in totals only" />
        <SelectItem value="false" label="Left out only (transfers)" />
      </SelectContent>
    </Select>

    {#if hasActiveFilters}
      <button type="button" class="inline-flex items-center gap-1 text-sm font-semibold text-data hover:underline" onclick={clearFilters}><X class="h-4 w-4" /> Clear</button>
    {/if}
  </div>
  {/if}
</div>

<div class="mt-[18px] flex flex-wrap items-start gap-5">
  <section class="min-w-0 flex-[3_1_520px] overflow-hidden rounded-[10px] border border-line bg-panel" aria-label={mode === "recurring" ? "Recurring" : "Transactions"}>
    {#if listMode}
      <div class="tabular flex flex-wrap gap-x-6 gap-y-1.5 border-b border-line bg-panel-2/50 px-5 py-3 text-sm">
        <span>In <b>{formatMoney(totalIncome, { sign: "always", cents: true, bare: true })}</b></span>
        <span>Out <b>{formatMoney(-totalExpenses, { cents: true, bare: true })}</b></span>
        {#if transferCount > 0}<span class="text-subtle">{transferCount} transfer{transferCount === 1 ? "" : "s"} not counted</span>{/if}
      </div>

      {#if serverTotal === 0 && !connected && !hasActiveFilters && mode === "transactions"}
        <div class="px-5 py-12 text-center">
          <p class="font-display text-lg font-semibold">Nothing recorded this month</p>
          <p class="mt-1 text-sm text-subtle">
            <a href="/settings" class="font-semibold text-data underline">Connect a bank</a> to bring in transactions, or add them yourself.
          </p>
        </div>
      {:else if serverTotal === 0 && connected && !synced}
        <p class="px-5 py-12 text-center text-sm text-subtle">Bringing in your bank's transactions…</p>
      {:else if transactions.length === 0}
        <p class="px-5 py-12 text-center text-sm text-subtle">
          {mode === "uncategorized" ? "Every transaction this month has a category." : hasActiveFilters ? "No transaction matches these filters." : hasSyncedData ? "No transactions this month." : "No transactions yet."}
        </p>
      {:else}
        <div class="hidden grid-cols-[64px_minmax(0,1fr)_minmax(0,0.8fr)_120px] gap-4 px-5 py-2.5 text-[13px] text-subtle md:grid" aria-hidden="true">
          {@render sortButton("date", "Date")}
          {@render sortButton("name", "Description")}
          <span class="font-medium">Category</span>
          {@render sortButton("amount", "Amount", true)}
        </div>
        <ul>
          {#each transactions as tx (tx.transactionId)}
            {@const selected = modalTx?.transactionId === tx.transactionId}
            {@const account = accountName(tx)}
            <li class="border-t border-track first:border-t-0 md:first:border-t">
              <button
                type="button"
                onclick={() => openEditModal(tx)}
                aria-current={selected ? "true" : undefined}
                class="grid w-full grid-cols-[minmax(0,1fr)_auto] items-start gap-x-4 gap-y-0.5 px-5 py-2.5 text-left hover:bg-panel-2/60 md:grid-cols-[64px_minmax(0,1fr)_minmax(0,0.8fr)_120px] {selected ? 'bg-panel-2' : ''}"
              >
                <span class="hidden pt-0.5 text-sm whitespace-nowrap text-subtle md:block">{shortDate(tx.date)}</span>
                <span class="min-w-0">
                  <span class="block truncate font-medium">{tx.name}</span>
                  <span class="mt-0.5 flex min-w-0 items-center gap-1.5 text-[13px] text-subtle md:hidden">
                    <span class="shrink-0">{shortDate(tx.date)}</span>
                    {#if needsCategory(tx)}
                      <span class="rounded-full border border-signal-line bg-signal-soft px-2 font-semibold whitespace-nowrap text-signal-text">Needs a category</span>
                    {:else}
                      <span class="truncate {leftOut(tx) ? 'italic' : ''}">· {categoryText(tx)}</span>
                    {/if}
                  </span>
                  {#if account || tx.pending}
                    <span class="hidden truncate text-[13px] text-subtle md:block">{account}{tx.pending ? `${account ? " · " : ""}pending` : ""}</span>
                  {/if}
                </span>
                <span class="hidden min-w-0 md:block">
                  {#if needsCategory(tx)}
                    <span class="inline-block rounded-full border border-signal-line bg-signal-soft px-2.5 py-0.5 text-[13px] font-semibold whitespace-nowrap text-signal-text">Needs a category</span>
                  {:else}
                    <span class="block truncate text-sm {leftOut(tx) ? 'text-subtle italic' : ''}">{categoryText(tx)}</span>
                  {/if}
                </span>
                <span class="tabular text-right font-medium whitespace-nowrap {leftOut(tx) ? 'text-subtle' : ''}">
                  {formatFlowAmount(tx.amount, tx.flow, tx.isoCurrencyCode)}
                </span>
              </button>
            </li>
          {/each}
        </ul>
        <div class="flex items-center justify-between border-t border-line px-5 py-3 text-sm text-subtle">
          <span class="tabular">{firstShown}–{lastShown} of {serverTotal}</span>
          <span class="flex gap-2">
            <Button variant="outline" disabled={serverPage <= 1} onclick={() => onPageChange?.(serverPage - 1)}>Previous</Button>
            <Button variant="outline" disabled={serverPage >= serverTotalPages} onclick={() => onPageChange?.(serverPage + 1)}>Next</Button>
          </span>
        </div>
      {/if}
    {:else}
      <div class="border-b border-line bg-panel-2/50 px-5 py-3 text-sm text-subtle">
        Payments that come back weekly, every two weeks, monthly or quarterly, found in your bank's transactions.
      </div>
      {#if !connected}
        <p class="px-5 py-12 text-center text-sm text-subtle"><a href="/settings" class="font-semibold text-data underline">Connect a bank</a> to find recurring payments.</p>
      {:else if !synced}
        <p class="px-5 py-12 text-center text-sm text-subtle">Recurring payments show up after the first sync.</p>
      {:else if recurringEntries.length === 0}
        <p class="px-5 py-12 text-center text-sm text-subtle">No recurring payments found yet.</p>
      {:else}
        <div class="hidden grid-cols-[minmax(0,1fr)_minmax(0,0.8fr)_110px_110px_120px] gap-4 px-5 py-2.5 text-[13px] font-medium text-subtle md:grid" aria-hidden="true">
          <span>Name</span><span>Category</span><span>How often</span><span>Last seen</span><span class="text-right">Usually</span>
        </div>
        <ul>
          {#each pagedRecurringEntries as entry (entry.merchantKey)}
            <li class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-4 gap-y-0.5 border-t border-track px-5 py-2.5 first:border-t-0 md:grid-cols-[minmax(0,1fr)_minmax(0,0.8fr)_110px_110px_120px] md:first:border-t">
              <span class="min-w-0">
                <span class="block truncate font-medium">{entry.displayName}</span>
                <span class="block text-[13px] text-subtle md:hidden"><span class="capitalize">{entry.cadence}</span> · {entry.occurrences} times · last {shortDate(entry.lastSeenDate)}</span>
              </span>
              <span class="col-start-1 row-start-2 truncate text-sm md:col-start-auto md:row-start-auto">{entry.resolvedCategory}</span>
              <span class="hidden text-sm capitalize md:block">{entry.cadence} <span class="text-subtle">· {entry.occurrences}×</span></span>
              <span class="hidden text-sm text-subtle md:block">{shortDate(entry.lastSeenDate)}</span>
              <span class="tabular col-start-2 row-span-2 row-start-1 text-right font-medium md:col-start-auto md:row-span-1 md:row-start-auto">
                {formatFlowAmount(entry.averageAmount, entry.flow)}
              </span>
            </li>
          {/each}
        </ul>
        {#if recurringTotalPages > 1}
          <div class="flex items-center justify-between border-t border-line px-5 py-3 text-sm text-subtle">
            <span class="tabular">{(recurringPage - 1) * recurringPageSize + 1}–{Math.min(recurringPage * recurringPageSize, recurringEntries.length)} of {recurringEntries.length}</span>
            <span class="flex gap-2">
              <Button variant="outline" disabled={recurringPage <= 1} onclick={() => recurringPage--}>Previous</Button>
              <Button variant="outline" disabled={recurringPage >= recurringTotalPages} onclick={() => recurringPage++}>Next</Button>
            </span>
          </div>
        {/if}
      {/if}
    {/if}
  </section>

  {#if listMode && !isMobile}
    <aside class="sticky top-4 hidden min-w-0 flex-[2_1_340px] md:block">
      {#if modalTx}
        <section class="flex flex-col gap-3.5 rounded-[10px] border-2 border-ink bg-panel p-5" aria-label="Edit {modalTx.name}">
          {@render editPanel(modalTx)}
        </section>
      {:else}
        <section class="rounded-[10px] border border-dashed border-control px-5 py-6 text-sm text-subtle">
          Choose a transaction to change its category or type, or to leave it out of your totals.
        </section>
      {/if}
    </aside>
  {/if}
</div>

{#snippet editPanel(tx: TransactionItem)}
  {@const account = accountName(tx)}
  <div>
    <div class="flex items-baseline justify-between gap-3">
      <h2 class="min-w-0 font-display text-2xl leading-tight font-semibold break-words">{tx.name}</h2>
      <span class="tabular font-display text-2xl font-semibold whitespace-nowrap">{formatFlowAmount(tx.amount, tx.flow, tx.isoCurrencyCode)}</span>
    </div>
    <p class="text-[13px] text-subtle">
      {shortDate(tx.date)}{account ? ` · ${account}` : ""}{tx.merchantName && tx.merchantName !== tx.name ? ` · merchant “${tx.merchantName}”` : ""}{tx.pending ? " · pending" : ""}
    </p>
    {#if sorting && uncategorizedCount > 0}
      <p class="text-[13px] text-subtle">{uncategorizedCount} to sort this month</p>
    {/if}
  </div>
  {@render editFormBody()}
  <div class="flex flex-wrap items-center justify-end gap-2.5">
    <button type="button" onclick={() => openDeleteModal(tx)} class="mr-auto text-sm font-semibold text-signal-text hover:underline">Delete</button>
    <button type="button" onclick={closeModal} class="h-11 px-4 font-semibold text-data hover:underline">Cancel</button>
    <Button size="lg" onclick={saveEdit} disabled={editSaving} class="max-md:h-[50px] max-md:w-full max-md:text-base">
      {editSaving ? "Saving…" : sorting && nextToSort(tx) ? "Save and next" : applyToSimilar ? "Save for similar ones too" : "Save"}
    </Button>
  </div>
{/snippet}

<!-- ── Shared form snippets ─────────────────────────────────────────────── -->

{#snippet createFormBody()}
  <div class="space-y-4">
    <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
      <div class="flex flex-col gap-1.5">
        <Label for="create-date">Date</Label>
        {#if isMobile}
          <!-- The phone's own date picker. -->
          <input
            id="create-date"
            type="date"
            value={createDate}
            max={new Date().toISOString().slice(0, 10)}
            onchange={(e) => {
              const v = (e.currentTarget as HTMLInputElement).value;
              if (v) createDateValue = parseDate(v);
            }}
            class="h-11 w-full rounded-md border border-control bg-panel px-3 text-ink"
          />
        {:else}
        <Popover.Root bind:open={datePickerOpen}>
          <Popover.Trigger class="flex h-11 w-full items-center rounded-md border border-control bg-panel px-3 text-[15px] text-ink">
            <CalendarIcon class="mr-2 h-4 w-4 shrink-0 text-subtle" />
            <span class={!createDate ? "text-subtle" : ""}>{formatDateDisplay(createDate)}</span>
          </Popover.Trigger>
          <Popover.Content align="start" class="w-auto p-0">
            <CalendarPicker type="single" bind:value={createDateValue} />
          </Popover.Content>
        </Popover.Root>
        {/if}
      </div>
      <div class="flex flex-col gap-1.5">
        <span class="text-sm font-medium" id="create-type-label">Type</span>
        <div class="flex h-11 overflow-hidden rounded-md border border-control" role="radiogroup" aria-labelledby="create-type-label">
          {#each [{ v: "expense", l: "Expense" }, { v: "income", l: "Income" }] as opt (opt.v)}
            <button
              type="button"
              role="radio"
              aria-checked={createFlow === opt.v}
              onclick={() => {
                if (createFlow === opt.v) return;
                createFlow = opt.v as "income" | "expense";
                createCategoryId = "";
                createSubCategoryId = "";
                createSelectedValue = "";
              }}
              class="flex-1 {createFlow === opt.v ? 'bg-panel-2 font-semibold text-ink' : 'text-subtle hover:text-ink'}"
            >{opt.l}</button>
          {/each}
        </div>
      </div>
    </div>
    <div class="flex flex-col gap-1.5">
      <Label>Description</Label>
      <Input class="h-11" placeholder="e.g. Coffee, Cash withdrawal…" bind:value={createName} />
    </div>
    <div class="flex flex-col gap-1.5">
      <Label>Amount</Label>
      <Input class="h-11" type="number" min="0" step="0.01" placeholder="0.00" bind:value={createAmount} />
    </div>
    <div class="flex flex-col gap-1.5">
      <Label>Category</Label>
      {#if isMobile}
        {@render choiceChips("Category", [{ id: "", name: "None" }, ...createFlowCategories], createCategoryId, handleCreateCategorySelect)}
        {@const subs = createFlowCategories.find((c) => c.id === createCategoryId)?.subCategories ?? []}
        {#if subs.length > 0}
          <span class="mt-1.5 text-sm font-medium">Sub-category</span>
          {@render choiceChips("Sub-category", [{ id: "", name: "None" }, ...subs], createSubCategoryId, (id) => handleCreateCategorySelect(id || createCategoryId))}
        {/if}
      {:else}
        <CategorySelect
          categories={createFlowCategories}
          bind:value={createSelectedValue}
          placeholder="No category"
          onchange={handleCreateCategorySelect}
          class="h-11"
        />
      {/if}
    </div>
  </div>
{/snippet}

<!-- Phones: tap targets in place of dropdowns (a dropdown opened inside a sheet would close it). -->
{#snippet choiceChips(label: string, options: { id: string; name: string }[], selected: string, onpick: (id: string) => void)}
  <div class="flex flex-wrap gap-2" role="radiogroup" aria-label={label}>
    {#each options as option (option.id)}
      {@const on = option.id === selected}
      <button
        type="button"
        role="radio"
        aria-checked={on}
        onclick={() => onpick(option.id)}
        class="min-h-10 rounded-full px-3.5 text-[15px] active:opacity-70 {on ? 'bg-ink font-medium text-canvas' : 'border border-control bg-panel'}"
      >{option.name}</button>
    {/each}
  </div>
{/snippet}

{#snippet editFormBody()}
  <div>
    <span class="mb-2 block text-sm font-medium" id="edit-cat-label">Category</span>
    <div class="flex flex-wrap gap-2 max-md:grid max-md:grid-cols-2" role="radiogroup" aria-labelledby="edit-cat-label">
      {#each suggestedCategories as cat (cat.id)}
        {@const on = editCategoryId === cat.id}
        <button type="button" role="radio" aria-checked={on} onclick={() => pickCategory(cat.id)}
          class="rounded-full px-3 py-2 text-sm max-md:min-h-12 max-md:rounded-[10px] max-md:text-left max-md:text-[15px] {on ? 'bg-ink font-medium text-canvas max-md:border-2 max-md:border-ink max-md:bg-panel-2 max-md:font-semibold max-md:text-ink' : 'border border-control hover:bg-panel-2'}">{cat.name}<span class="max-md:hidden">{on ? " ✓" : ""}</span></button>
      {/each}
      <button type="button" onclick={() => (showAllCategories = !showAllCategories)} aria-expanded={showAllCategories}
        class="rounded-full border border-dashed border-control px-3 py-2 text-sm text-data hover:bg-panel-2 max-md:min-h-12 max-md:rounded-[10px] max-md:text-left max-md:text-[15px]">All categories…</button>
    </div>
    {#if showAllCategories}
      <div class="mt-2.5">
        {#if isMobile}
          {@render choiceChips("All categories", editFlowCategories, editCategoryId, (id) => { pickCategory(id); showAllCategories = false; })}
        {:else}
          <CategorySelect categories={editFlowCategories} bind:value={editSelectedValue} placeholder="Choose a category" onchange={handleCategorySelect} class="h-11" />
        {/if}
      </div>
    {/if}
  </div>
  <div class="flex flex-wrap gap-3">
    {#if editSubCategories.length > 0}
      <div class="flex min-w-0 flex-[1_1_140px] flex-col gap-1.5 max-md:basis-full">
        <Label>Sub-category</Label>
        {#if isMobile}
          {@render choiceChips("Sub-category", [{ id: "", name: "None" }, ...editSubCategories], editSubCategoryId, (id) => { editSubCategoryId = id; editSelectedValue = id || editCategoryId; })}
        {:else}
        <Select type="single" value={editSubCategoryId} onValueChange={(v) => { editSubCategoryId = v; editSelectedValue = v || editCategoryId; }}>
          <SelectTrigger class="!h-11 w-full border-control">{editSubCategories.find((sc) => sc.id === editSubCategoryId)?.name ?? "None"}</SelectTrigger>
          <SelectContent>
            <SelectItem value="" label="None" />
            {#each editSubCategories as sub (sub.id)}<SelectItem value={sub.id} label={sub.name} />{/each}
          </SelectContent>
        </Select>
        {/if}
      </div>
    {/if}
    <div class="flex min-w-0 flex-[1_1_140px] flex-col gap-1.5">
      <span class="text-sm font-medium" id="edit-type-label">Type</span>
      <div class="flex h-11 overflow-hidden rounded-md border border-control" role="radiogroup" aria-labelledby="edit-type-label">
        {#each [{ v: "expense", l: "Expense" }, { v: "income", l: "Income" }] as opt (opt.v)}
          <button
            type="button"
            role="radio"
            aria-checked={editFlow === opt.v}
            onclick={() => { if (editFlow !== opt.v) { editFlow = opt.v as "income" | "expense"; editCategoryId = ""; editSubCategoryId = ""; editSelectedValue = ""; } }}
            class="flex-1 {editFlow === opt.v ? 'bg-panel-2 font-semibold text-ink' : 'text-subtle hover:text-ink'}"
          >{opt.l}</button>
        {/each}
      </div>
    </div>
  </div>
  <label class="flex cursor-pointer items-center gap-2.5 text-sm">
    <Checkbox bind:checked={editIsInternal} class="size-5 shrink-0" />
    <span>Transfer between my accounts (left out of totals)</span>
  </label>
  <div class="rounded-lg border border-line bg-panel-2/50 p-3">
    <label class="flex cursor-pointer items-center gap-2.5 font-semibold">
      <Checkbox bind:checked={applyToSimilar} class="size-5 shrink-0" />
      <span>Also change similar transactions</span>
    </label>
    <p class="mt-1.5 ml-[30px] text-[13px] text-subtle">
      Others from this merchant, in any month.{#if similarOnPage.length > 0}{" "}On this page: {similarOnPage.map((t) => shortDate(t.date)).join(", ")}{similarOnPage.some(needsCategory) ? `; ${similarOnPage.filter(needsCategory).length} without a category` : ""}.{/if}
    </p>
  </div>
{/snippet}

<!-- ── Create Transaction ───────────────────────────────────────────────── -->
{#if isMobile}
  <Drawer.Root bind:open={createModalOpen}>
    <Drawer.Content>
      <Drawer.Header class="text-left">
        <Drawer.Title>Add transaction</Drawer.Title>
        <Drawer.Description>Log a manual transaction not captured by your bank.</Drawer.Description>
      </Drawer.Header>
      <div class="overflow-y-auto px-4 pb-2">{@render createFormBody()}</div>
      <Drawer.Footer>
        <Button onclick={saveCreate} disabled={createSaving || !createName.trim() || !createDate || !createAmount}>
          {createSaving ? "Saving…" : "Add transaction"}
        </Button>
        <Button variant="outline" onclick={() => (createModalOpen = false)}>Cancel</Button>
      </Drawer.Footer>
    </Drawer.Content>
  </Drawer.Root>
{:else}
  <Dialog.Root bind:open={createModalOpen}>
    <Dialog.Content class="sm:max-w-md">
      <Dialog.Header>
        <Dialog.Title>Add transaction</Dialog.Title>
        <Dialog.Description>Log a manual transaction not captured by your bank.</Dialog.Description>
      </Dialog.Header>
      <div class="py-2">{@render createFormBody()}</div>
      <Dialog.Footer>
        <Button variant="outline" onclick={() => (createModalOpen = false)}>Cancel</Button>
        <Button onclick={saveCreate} disabled={createSaving || !createName.trim() || !createDate || !createAmount}>
          {createSaving ? "Saving…" : "Add transaction"}
        </Button>
      </Dialog.Footer>
    </Dialog.Content>
  </Dialog.Root>
{/if}

<!-- ── Edit Transaction (phone; on larger screens it's the side panel) ──── -->
{#if isMobile}
  <Drawer.Root open={modalMode === "edit" && modalTx !== null} onOpenChange={(v) => { if (!v) closeModal(); }}>
    <Drawer.Content>
      <Drawer.Title class="sr-only">Edit {modalTx?.name ?? "transaction"}</Drawer.Title>
      <div class="flex flex-col gap-3.5 overflow-y-auto px-4 pt-3 pb-6">
        {#if modalTx}{@render editPanel(modalTx)}{/if}
      </div>
    </Drawer.Content>
  </Drawer.Root>
{/if}

<!-- ── Delete Transaction ──────────────────────────────────────────────── -->
<DeleteModal
  bind:open={deleteModalOpen}
  title="Delete transaction"
  description={deleteTx ? `"${deleteTx.name}" will be permanently removed.` : undefined}
  onconfirm={confirmDelete}
  loading={deleteLoading}
/>
