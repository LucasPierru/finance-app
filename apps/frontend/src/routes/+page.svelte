<svelte:options runes={true} />

<script lang="ts">
  /**
   * Overview (design direction A, "Ice and ink"): the month's finding first, then the figures,
   * the pace chart, net worth, what needs attention, the budget and the latest transactions.
   */
  import type { BudgetPlan, NetWorth, TransactionSummary } from "@finance-app/shared-types";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import PaceChart from "#lib/components/overview/PaceChart.svelte";
  import BudgetPaceBar from "#lib/components/overview/BudgetPaceBar.svelte";
  import UnbudgetedPanel from "#lib/components/overview/UnbudgetedPanel.svelte";
  import { bankState, bankLoading, syncBankData } from "#lib/stores/banking.ts";
  import { createTransactionRequest } from "#lib/stores/ui.ts";
  import { authState, setOnboardingFinished } from "#lib/stores/auth.ts";
  import { errorMessage, notify } from "#lib/stores/notifications.ts";
  import { emptyBankState, emptyFinanceState, getEffectiveFinanceView } from "#lib/utils/finance-view.ts";
  import { buildCurrentMonthCosts, type CostItem } from "#lib/utils/budget.ts";
  import { formatDateLabel, getMonthKey, getPreviousMonthKey } from "#lib/utils/date.ts";
  import { toDisplayTransaction } from "#lib/utils/home-transactions.ts";
  import { formatFlowAmount, formatMoney } from "#lib/utils/money.ts";
  import {
    budgetLines,
    cumulativeByDay,
    monthClock,
    monthStory,
    unbudgetedByCategory,
  } from "#lib/utils/overview.ts";

  const monthKey = $derived<string>(page.data.txMonth ?? getMonthKey(new Date()));
  const previousKey = $derived(getPreviousMonthKey(monthKey));
  const monthDate = $derived(new Date(Number(monthKey.slice(0, 4)), Number(monthKey.slice(5, 7)) - 1, 1));
  const monthLong = $derived(monthDate.toLocaleDateString("en-CA", { month: "long" }));
  const monthShort = $derived(monthDate.toLocaleDateString("en-CA", { month: "short" }));
  const previousLong = $derived(
    new Date(monthDate.getFullYear(), monthDate.getMonth() - 1, 1).toLocaleDateString("en-CA", { month: "long" }),
  );
  const clock = $derived(monthClock(monthKey));

  const current = $derived<TransactionSummary | null>(page.data.currentMonthSummary ?? null);
  const previous = $derived<TransactionSummary | null>(page.data.previousMonthSummary ?? null);
  const story = $derived(monthStory(monthKey, previousKey, current, previous, clock));

  const currentCumulative = $derived(cumulativeByDay(current?.dailyExpenseBreakdown, clock.days));
  // Up to today, or to the latest transaction if one is dated later (a pending one, a manual entry).
  const chartDays = $derived(
    Math.max(
      clock.elapsed,
      ...(current?.dailyExpenseBreakdown ?? []).map((d) => Math.min(Number(d.date.slice(8, 10)), clock.days)),
    ),
  );
  const previousCumulative = $derived.by(() => {
    const hasPrevious = previous && previous.totalExpenses > 0;
    if (!hasPrevious) return [];
    const days = new Date(monthDate.getFullYear(), monthDate.getMonth(), 0).getDate();
    return cumulativeByDay(previous.dailyExpenseBreakdown, days);
  });

  // The favorite plan comes first from the server.
  const plans = $derived<BudgetPlan[]>(page.data.budgetPlans ?? []);
  const plan = $derived(plans.find((p) => p.isFavorite) ?? plans[0] ?? null);
  const financeView = $derived(
    getEffectiveFinanceView(
      page.data.initialFinanceState ?? emptyFinanceState,
      page.data.initialBankState ?? emptyBankState,
      page.data.allCategories ?? [],
    ),
  );
  const costs = $derived<CostItem[]>(
    buildCurrentMonthCosts(
      current?.categoryBreakdown ?? [],
      current?.subCategoryBreakdown ?? [],
      page.data.allCategories ?? [],
      financeView.costs,
    ),
  );
  const lines = $derived(budgetLines(plan, costs));
  const planTotal = $derived(lines.reduce((sum, l) => sum + l.budget, 0));
  const planLeft = $derived(lines.reduce((sum, l) => sum + Math.max(l.budget - l.spent, 0), 0));
  const overLines = $derived(lines.filter((l) => l.over));

  // The store holds the latest sync's result; before any sync this visit, the server's state.
  const bank = $derived($bankState.connected ? $bankState : (page.data.initialBankState ?? emptyBankState));
  // Shown once there's something to add up: a bank balance or an item added on Net worth.
  const netWorth = $derived.by(() => {
    const worth: NetWorth | null = page.data.netWorth ?? null;
    return worth && (worth.accounts.length > 0 || worth.manual.length > 0) ? worth : null;
  });
  // The card's changes and sparkline come from the last year of daily totals.
  const worthHistory = $derived(netWorth?.history ?? []);
  function worthChange(from: Date): number | null {
    const key = from.toLocaleDateString("en-CA");
    const start = worthHistory.find((p) => p.date >= key);
    const end = worthHistory[worthHistory.length - 1];
    return start && end && start !== end ? end.total - start.total : null;
  }
  const worthMonth = $derived.by(() => {
    const d = new Date();
    return worthChange(new Date(d.getFullYear(), d.getMonth(), 1));
  });
  const worthYear = $derived.by(() => {
    const d = new Date();
    d.setFullYear(d.getFullYear() - 1);
    // Only "in a year" when the history really reaches back that far.
    return worthHistory[0] && worthHistory[0].date <= d.toLocaleDateString("en-CA") ? worthChange(d) : null;
  });
  const sparkline = $derived.by(() => {
    if (worthHistory.length < 2) return "";
    const values = worthHistory.map((p) => p.total);
    const lo = Math.min(...values);
    const span = Math.max(...values) - lo || 1;
    const last = values.length - 1;
    return values.map((v, i) => `${i === 0 ? "M" : "L"}${((i / last) * 120).toFixed(1)} ${(34 - ((v - lo) / span) * 30).toFixed(1)}`).join(" ");
  });
  const sparkStart = $derived(
    worthHistory[0] ? new Date(`${worthHistory[0].date}T12:00:00`).toLocaleDateString("en-CA", { month: "short", year: "numeric" }) : "",
  );
  const uncategorized = $derived<number>(current?.uncategorizedCount ?? 0);
  // Spending that isn't in any of the plan's lines.
  // The same spending, by category, so a transaction filed in the wrong category stands out.
  const unbudgeted = $derived(unbudgetedByCategory(plan, current, page.data.allCategories ?? [], monthKey));
  const everythingElse = $derived(Math.max((current?.totalExpenses ?? 0) - lines.reduce((sum, l) => sum + l.spent, 0), 0));
  // A bank that needs a new sign-in stays flagged after a reload, not only right after a sync.
  const syncErrors = $derived.by(() => {
    const errors = [...($bankState.syncErrors ?? [])];
    for (const c of $bankState.connections) {
      const message = `${c.institutionName ?? "A bank"} needs you to sign in again. Reconnect it in Settings.`;
      if (c.loginRequired && !errors.includes(message)) errors.push(message);
    }
    return errors;
  });
  const lastSync = $derived(
    bank.lastSyncAt
      ? new Date(bank.lastSyncAt).toLocaleTimeString("en-CA", { hour: "numeric", minute: "2-digit" })
      : null,
  );

  const recent = $derived((page.data.pagedTransactions?.transactions ?? []).map(toDisplayTransaction));
  const transactionCount = $derived<number>(page.data.pagedTransactions?.total ?? 0);

  const todayLine = $derived(
    clock.isCurrent
      ? `${new Date().toLocaleDateString("en-CA", { weekday: "long", month: "short", day: "numeric" })} · day ${clock.elapsed} of ${clock.days}`
      : `${clock.days} days`,
  );

  function monthHref(key: string) {
    const params = new URLSearchParams(page.url.search);
    params.set("month", key);
    return `?${params}`;
  }
  const nextKey = $derived(getMonthKey(new Date(monthDate.getFullYear(), monthDate.getMonth() + 1, 1)));

  async function addTransaction() {
    await goto("/transactions");
    createTransactionRequest.update((n) => n + 1);
  }

  function sync() {
    // Failures are shown by the banner below (and by the bank card in Settings).
    syncBankData().catch(() => {});
  }

  // Offered until the user finishes the setup or says not to show it again (FIN-FR-65).
  const showSetup = $derived($authState.user?.onboardingFinished === false);
  async function dismissSetup() {
    try {
      await setOnboardingFinished(true);
    } catch (error) {
      notify(`That couldn't be saved (${errorMessage(error, "network error")}).`);
    }
  }
</script>

<svelte:head><title>Overview · Runway</title></svelte:head>

<div class="flex flex-col gap-5">
  <header class="flex flex-wrap items-center justify-between gap-4">
    <div class="flex items-center gap-2">
      <a
        href={monthHref(previousKey)}
        aria-label="Previous month"
        class="grid h-11 w-11 place-items-center rounded-md border border-control bg-panel text-ink hover:bg-panel-2"
      >
        <span aria-hidden="true" class="-mt-1 font-sans text-[28px] leading-none">‹</span>
      </a>
      <div>
        <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] md:text-[32px]">
          {monthLong}
          {monthDate.getFullYear()}
        </h1>
        <p class="text-sm text-subtle">{todayLine}</p>
      </div>
      {#if clock.isCurrent}
        <span
          aria-hidden="true"
          title="This is the current month"
          class="grid h-11 w-11 cursor-not-allowed place-items-center rounded-md border border-control bg-panel text-ink opacity-45"
        >
          <span aria-hidden="true" class="-mt-1 font-sans text-[28px] leading-none">›</span>
        </span>
      {:else}
        <a
          href={monthHref(nextKey)}
          aria-label="Next month"
          class="grid h-11 w-11 place-items-center rounded-md border border-control bg-panel text-ink hover:bg-panel-2"
        >
          <span aria-hidden="true" class="-mt-1 font-sans text-[28px] leading-none">›</span>
        </a>
      {/if}
    </div>
    <div class="flex w-full flex-wrap items-center justify-end gap-2.5 sm:w-auto">
      {#if bank.connected}
        {#if lastSync}<span class="mr-auto text-sm text-subtle sm:mr-0">Synced {lastSync}</span>{/if}
        <button
          type="button"
          onclick={sync}
          disabled={$bankLoading}
          class="h-11 rounded-md border border-control bg-panel px-4 font-semibold hover:bg-panel-2 disabled:opacity-60"
        >
          {$bankLoading ? "Syncing…" : "Sync now"}
        </button>
      {/if}
      <button
        type="button"
        onclick={addTransaction}
        class="h-11 rounded-md bg-ink px-4 font-semibold text-canvas hover:opacity-90"
      >
        <span class="sm:hidden">Add</span><span class="hidden sm:inline">Add transaction</span>
      </button>
    </div>
  </header>

  {#if syncErrors.length > 0 || showSetup}
    <div class="grid grid-cols-[repeat(auto-fit,minmax(320px,1fr))] gap-3">
      {#each syncErrors as error, i (i)}
        <div class="flex flex-wrap items-center gap-3 rounded-[10px] border border-signal-line bg-signal-soft px-4 py-3" role="alert">
          <span class="h-2.5 w-2.5 shrink-0 rounded-full bg-signal" aria-hidden="true"></span>
          <span class="min-w-0 flex-[1_1_220px]"><b>A bank didn’t sync.</b> {error}</span>
          <a href="/settings" class="inline-flex h-11 items-center rounded-md bg-ink px-3.5 font-semibold text-canvas">Open Settings</a>
        </div>
      {/each}
      {#if showSetup}
        <div class="flex flex-wrap items-center gap-3 rounded-[10px] border border-line bg-panel px-4 py-3">
          <span class="min-w-0 flex-[1_1_220px]"><b>Finish setting up.</b> Your bank or regular entries, categories, a first plan and the projection: a few minutes.</span>
          <button type="button" onclick={dismissSetup} class="text-sm font-semibold text-subtle hover:text-ink">Don't show again</button>
          <a href="/welcome" class="inline-flex h-11 items-center rounded-md border border-control px-3.5 font-semibold hover:bg-panel-2">Continue setup</a>
        </div>
      {/if}
    </div>
  {/if}

  <div class="grid gap-5 lg:grid-cols-[minmax(0,2fr)_minmax(300px,1fr)]">
    <!-- The month: finding, figures, pace -->
    <section
      class="flex min-w-0 flex-[2_1_560px] flex-col gap-4.5 rounded-[10px] border border-line bg-panel p-5 md:p-6"
      aria-labelledby="month-title"
    >
      <h2
        id="month-title"
        class="font-display text-2xl leading-tight font-semibold tracking-[-0.02em] md:text-[28px]"
      >
        {story.title}
      </h2>
      <dl class="grid grid-cols-2 gap-4 border-b border-rule pb-4 sm:grid-cols-4">
        {#each story.figures as figure (figure.label)}
          <div>
            <dt class="text-sm text-subtle">{figure.label}</dt>
            <dd class="font-display text-[26px] font-semibold whitespace-nowrap md:text-[28px]">{figure.value}</dd>
            {#if figure.note}
              <dd class="text-[13px] {figure.alert ? 'font-semibold text-signal-text' : 'text-subtle'}">
                {figure.note}
              </dd>
            {/if}
          </div>
        {/each}
      </dl>
      {#if story.spent > 0 || previousCumulative.length > 0}
        <PaceChart
          current={currentCumulative}
          previous={previousCumulative}
          elapsed={chartDays}
          today={clock.elapsed}
          plan={planTotal > 0 ? planTotal : null}
          monthLabel={monthLong}
          {monthShort}
          previousLabel={previousLong}
          isCurrentMonth={clock.isCurrent}
        />
      {:else}
        <p class="py-10 text-center text-subtle">
          Spending will appear here as transactions come in.
          {#if !bank.connected}<a href="/settings" class="font-semibold text-data underline">Connect a bank</a> or
            <button type="button" class="font-semibold text-data underline" onclick={addTransaction}
              >add one yourself</button
            >.{/if}
        </p>
      {/if}
    </section>

    <div class="flex min-w-0 flex-[1_1_300px] flex-col gap-5">
      {#if netWorth}
        <section class="rounded-[10px] bg-nav p-6 text-nav-text" aria-labelledby="net-worth-title">
          <div class="flex items-baseline justify-between">
            <h2 id="net-worth-title" class="text-[15px] font-semibold">Net worth</h2>
            <a href="/net-worth" class="text-sm text-nav-accent underline hover:no-underline">Details</a>
          </div>
          <p class="tabular mt-1.5 font-display text-5xl leading-[1.05] font-semibold tracking-[-0.02em]">
            {formatMoney(netWorth.total)}
          </p>
          {#if worthMonth !== null || worthYear !== null}
            <p class="tabular text-sm text-nav-muted">
              {[
                worthMonth !== null ? `${formatMoney(worthMonth, { sign: "always" })} this month` : "",
                worthYear !== null ? `${formatMoney(worthYear, { sign: "always" })} in a year` : "",
              ].filter(Boolean).join(" · ")}
            </p>
          {/if}
          {#if sparkline}
            <svg width="100%" height="56" viewBox="0 0 120 38" preserveAspectRatio="none" aria-hidden="true" class="mt-3">
              <path d={sparkline} fill="none" class="stroke-nav-accent" stroke-width="2.5" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
            </svg>
          {/if}
          <div class="mt-1 flex flex-wrap justify-between gap-x-3 text-[13px] text-nav-muted">
            <span>{sparkline ? sparkStart : ""}</span>
            <span class="tabular">Assets {formatMoney(netWorth.assets)} · Debts {formatMoney(netWorth.debts)}</span>
          </div>
        </section>
      {/if}

      <section class="flex-1 rounded-[10px] border border-line bg-panel px-6 py-5" aria-labelledby="needs-title">
        <h2 id="needs-title" class="mb-2 font-display text-xl font-semibold">Needs you</h2>
        {#if overLines.length === 0 && uncategorized === 0}
          <p class="text-subtle">Nothing right now.</p>
        {/if}
        {#if uncategorized > 0}
          <a href="/transactions?month={monthKey}&view=uncategorized" class="flex justify-between gap-3 border-b border-rule py-2.5 last:border-b-0 hover:text-data">
            <span>{uncategorized} transaction{uncategorized === 1 ? "" : "s"} without a category</span>
            <span class="font-semibold text-data">Sort</span>
          </a>
        {/if}
        {#each overLines as line (line.id)}
          <a
            href="/budget"
            class="flex justify-between gap-3 border-b border-rule py-2.5 last:border-b-0 hover:text-data"
          >
            <span>{line.name} is over by {formatMoney(line.spent - line.budget)}</span>
            <span class="font-semibold whitespace-nowrap text-signal-text">
              {Math.round((line.spent / line.budget) * 100)}%
            </span>
          </a>
        {/each}
      </section>
    </div>

    {#if plan && lines.length > 0}
      <section
        class="min-w-0 flex-[2_1_560px] rounded-[10px] border border-line bg-panel p-5 md:p-6"
        aria-labelledby="budget-title"
      >
        <div class="mb-3.5 flex flex-wrap items-baseline justify-between gap-2">
          <h2 id="budget-title" class="font-display text-xl font-semibold">
            <a href="/budget" class="hover:text-data">Budget · {plan.name}</a>
          </h2>
          <span class="text-sm text-subtle">
            {#if clock.isCurrent}Tick marks {Math.round(clock.progress * 100)}% of the month ·{/if}
            {formatMoney(planLeft)} left in {lines.length} line{lines.length === 1 ? "" : "s"}
          </span>
        </div>
        <div class="grid grid-cols-[repeat(auto-fit,minmax(240px,1fr))] gap-x-8 gap-y-4">
          {#each lines as line (line.id)}
            <BudgetPaceBar {line} progress={clock.progress} />
          {/each}
        </div>
        {#if everythingElse > 0.5}
          <UnbudgetedPanel
            total={everythingElse}
            monthSpending={current?.totalExpenses ?? 0}
            monthLabel={monthLong}
            rows={unbudgeted}
            editHref="/budget/{plan.id}/edit"
          />
        {/if}
      </section>
    {:else}
      <section
        class="flex min-w-0 flex-[2_1_560px] flex-col items-start gap-3 rounded-[10px] border border-line bg-panel p-5 md:p-6"
      >
        <h2 class="font-display text-xl font-semibold">No budget yet</h2>
        <p class="text-subtle">A plan shows how each category is doing against the month as it goes.</p>
        <a href="/budget/new" class="inline-flex h-11 items-center rounded-md bg-ink px-4 font-semibold text-canvas">
          Create a plan
        </a>
      </section>
    {/if}

    <section
      class="min-w-0 flex-[1_1_300px] rounded-[10px] border border-line bg-panel px-6 py-5"
      aria-labelledby="recent-title"
    >
      <div class="mb-1.5 flex items-baseline justify-between">
        <h2 id="recent-title" class="font-display text-xl font-semibold">Recent</h2>
        {#if transactionCount > 0}
          <a href="/transactions?month={monthKey}" class="text-sm font-medium text-data hover:text-ink">
            All {transactionCount}
          </a>
        {/if}
      </div>
      {#if recent.length === 0}
        <p class="py-4 text-subtle">No transactions this month.</p>
      {:else}
        <ul>
          {#each recent as tx (tx.id)}
            <li class="grid grid-cols-[52px_minmax(0,1fr)_auto] items-center gap-2.5 border-b border-rule py-2 text-sm last:border-b-0">
              <span class="text-subtle">{formatDateLabel(tx.dateValue)}</span>
              <span class="truncate" title={tx.name}>
                {tx.name}
                {#if tx.isTransfer}<span class="text-[13px] text-subtle"> · transfer</span>{/if}
              </span>
              <span class="tabular font-medium whitespace-nowrap {tx.isTransfer ? 'text-subtle' : ''}">
                {formatFlowAmount(tx.amount, tx.flow, tx.isoCurrencyCode)}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  </div>
</div>
