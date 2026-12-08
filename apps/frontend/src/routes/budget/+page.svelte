<svelte:options runes={true} />

<script lang="ts">
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { emptyBankState, emptyFinanceState, getEffectiveFinanceView } from "#lib/utils/finance-view.ts";
  import { httpDeleteBudgetPlan, httpPutBudgetPlan, httpPutBudgetPlanFavorite } from "#lib/requests/budget.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import BudgetPlanForm from "#lib/components/BudgetPlanForm.svelte";
  import DeleteModal from "#lib/components/DeleteModal.svelte";
  import * as Dialog from "#lib/components/ui/dialog/index.ts";
  import MonthHeader from "#lib/components/shell/MonthHeader.svelte";
  import type { BudgetPlan, BudgetPlanItem } from "@finance-app/shared-types";
  import {
    itemProgress,
    buildCurrentMonthCosts,
    buildPlanHealth,
    formatTargetMonth,
    isFundItem,
    isSpendingItem,
    planToBody,
    type CostItem,
  } from "#lib/utils/budget.ts";
  import { formatMoney } from "#lib/utils/money.ts";
  import { lineName, monthClock } from "#lib/utils/overview.ts";
  import { getMonthKey } from "#lib/utils/date.ts";
  import { inputNumber, type NumberInputValue } from "#lib/utils/number-input.ts";
  import { ChevronDown, Star, X } from "lucide-svelte";
  import PickerSheet from "#lib/components/shell/PickerSheet.svelte";
  import { errorMessage, notify } from "#lib/stores/notifications.ts";

  const financeState = $derived(page.data.initialFinanceState ?? emptyFinanceState);
  const bankState = $derived(page.data.initialBankState ?? emptyBankState);
  const allCategories = $derived(page.data.allCategories ?? []);
  const financeView = $derived(getEffectiveFinanceView(financeState, bankState, allCategories));
  const currentMonthSummary = $derived(page.data.currentMonthSummary);
  const selectedMonth = $derived(page.data.month ?? getMonthKey(new Date()));

  const currentMonthCosts = $derived<CostItem[]>(
    buildCurrentMonthCosts(
      currentMonthSummary?.categoryBreakdown ?? [],
      currentMonthSummary?.subCategoryBreakdown ?? [],
      allCategories,
      financeView.costs,
    ),
  );

  let budgetPlans = $state<BudgetPlan[]>(page.data.budgetPlans ?? []);

  let selectedPlanId = $state<string | null>(null);
  const selectedPlan = $derived(budgetPlans.find((p) => p.id === selectedPlanId) ?? budgetPlans[0] ?? null);

  $effect(() => {
    if (budgetPlans.length > 0 && (selectedPlanId === null || !budgetPlans.find((p) => p.id === selectedPlanId))) {
      selectedPlanId = budgetPlans[0].id;
    }
  });

  // Month navigation
  const isCurrentMonth = $derived(selectedMonth === getMonthKey(new Date()));

  const planHealth = $derived(selectedPlan ? buildPlanHealth(selectedPlan, currentMonthCosts) : null);
  const clock = $derived(monthClock(selectedMonth));
  const monthName = $derived(new Date(`${selectedMonth}-15`).toLocaleDateString("en-CA", { month: "long" }));

  type Line = { id: string; name: string; spent: number; budget: number; share: number; over: boolean; status: string; ahead: boolean };

  /** A line's status in words: how its spending compares with how much of the month has gone. */
  function lineStatus(spent: number, budget: number): { status: string; ahead: boolean } {
    if (spent > budget) return { status: `Over by ${formatMoney(spent - budget)}`, ahead: true };
    if (budget <= 0) return { status: "", ahead: false };
    const share = spent / budget;
    if (!clock.isCurrent) return { status: share >= 0.98 ? "Used" : `${formatMoney(budget - spent)} unused`, ahead: false };
    if (share >= 0.98) return { status: "Used", ahead: false };
    if (spent === 0) return { status: "Nothing yet", ahead: false };
    if (share > clock.progress + 0.1) return { status: "A bit ahead", ahead: true };
    if (share < clock.progress - 0.15) return { status: "Under pace", ahead: false };
    return { status: "On pace", ahead: false };
  }

  const lines = $derived.by<Line[]>(() => {
    if (!selectedPlan) return [];
    return selectedPlan.items
      .filter((item) => isSpendingItem(item) && (item.flow ?? "expense") === "expense")
      .map((item) => {
        const { spent, monthly, over } = itemProgress(item, currentMonthCosts);
        return {
          id: item.id,
          name: lineName(item),
          spent,
          budget: monthly,
          share: monthly > 0 ? Math.min(spent / monthly, 1) : spent > 0 ? 1 : 0,
          over,
          ...lineStatus(spent, monthly),
        };
      });
  });
  const incomeItems = $derived(selectedPlan ? selectedPlan.items.filter((i) => isSpendingItem(i) && i.flow === "income") : []);
  const fundItems = $derived(selectedPlan ? selectedPlan.items.filter(isFundItem) : []);
  const linesSpent = $derived(lines.reduce((sum, l) => sum + l.spent, 0));
  const everythingElse = $derived(Math.max((currentMonthSummary?.totalExpenses ?? 0) - linesSpent, 0));

  const headline = $derived.by(() => {
    if (!planHealth || lines.length === 0) return null;
    const over = lines.filter((l) => l.over);
    const onTrack = lines.length - over.length;
    const left = planHealth.totalBudget - planHealth.totalSpent;
    const tense = clock.isCurrent ? "" : "ended ";
    let title: string;
    if (over.length === 0) title = `All ${lines.length} lines ${clock.isCurrent ? "on track" : "within budget"}`;
    else if (over.length === 1)
      title = `${onTrack > 0 ? `${onTrack} line${onTrack === 1 ? "" : "s"} on track, ` : ""}${over[0].name} ${formatMoney(over[0].spent - over[0].budget)} over`;
    else title = `${over.length} lines over budget`;
    const ahead = lines.filter((l) => l.ahead && !l.over).map((l) => l.name);
    const sub =
      (left >= 0
        ? `${formatMoney(left)} ${tense}left of ${formatMoney(planHealth.totalBudget)} planned.`
        : `${formatMoney(-left)} over the ${formatMoney(planHealth.totalBudget)} planned.`) +
      (ahead.length > 0 ? ` ${ahead.slice(0, 2).join(" and ")} ${ahead.length === 1 ? "is" : "are"} ahead of the month.` : "");
    return { title, sub };
  });

  // Phone summary card: what's left of the spending lines, and per day for the rest of the month.
  const planLeft = $derived(planHealth ? planHealth.totalBudget - planHealth.totalSpent : 0);
  const spentShare = $derived(planHealth && planHealth.totalBudget > 0 ? planHealth.totalSpent / planHealth.totalBudget : 0);
  const daysLeft = $derived(clock.isCurrent ? clock.days - clock.elapsed : 0);

  // Phone header: the plan and the month are chosen in bottom sheets.
  let planSheetOpen = $state(false);
  let monthSheetOpen = $state(false);
  const phoneMonths = $derived.by(() => {
    const now = new Date();
    return Array.from({ length: 24 }, (_, i) => {
      const d = new Date(now.getFullYear(), now.getMonth() - i, 1);
      return {
        value: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`,
        label: d.toLocaleDateString("en-CA", { month: "long", year: "numeric" }),
        note: i === 0 ? "This month" : undefined,
      };
    });
  });

  const toInvest = $derived(planHealth ? planHealth.budgetIncome - planHealth.totalBudget - planHealth.setAside : 0);
  function handleMonthChange(month: string) {
    const params = new URLSearchParams(page.url.search);
    params.set("month", month);
    goto(`?${params}`, { reset: false });
  }


  // Edit modal state (desktop only)
  let showModal = $state(false);
  let editingPlan = $state<BudgetPlan | null>(null);
  let modalSubmitFn = $state<(() => Promise<void>) | undefined>(undefined);
  let modalSubmitting = $state(false);

  // Delete confirmation modal
  let deleteModalOpen = $state(false);
  let deletingPlan = $state<BudgetPlan | null>(null);
  let deleteLoading = $state(false);

  function openModal() {
    editingPlan = null;
    showModal = true;
  }

  function openEditModal(plan: BudgetPlan) {
    editingPlan = plan;
    showModal = true;
  }

  function closeModal() {
    showModal = false;
    editingPlan = null;
  }

  function handlePlanCreated(plan: BudgetPlan) {
    budgetPlans = [...budgetPlans, plan];
    closeModal();
  }

  function handlePlanUpdated(plan: BudgetPlan) {
    budgetPlans = budgetPlans.map((p) => (p.id === plan.id ? plan : p));
    closeModal();
  }

  async function handleFavoritePlan(planId: string) {
    try {
      await httpPutBudgetPlanFavorite(planId);
      budgetPlans = budgetPlans.map((p) => ({ ...p, isFavorite: p.id === planId }));
    } catch (error) {
      notify(`The favorite plan couldn't be changed (${errorMessage(error, "network error")}).`);
    }
  }

  // "Update saved" dialog for a buffer fund or a savings goal
  let savedDialogOpen = $state(false);
  let savedPlan = $state<BudgetPlan | null>(null);
  let savedItemIndex = $state(-1);
  let savedValue = $state<NumberInputValue>("");
  let savedSaving = $state(false);
  let savedError = $state<string | null>(null);
  const savedItem = $derived<BudgetPlanItem | null>(savedPlan?.items[savedItemIndex] ?? null);

  function openSavedDialog(plan: BudgetPlan, item: BudgetPlanItem) {
    savedPlan = plan;
    savedItemIndex = plan.items.indexOf(item);
    savedValue = String(item.savedAmount);
    savedError = null;
    savedDialogOpen = true;
  }

  async function saveSavedAmount() {
    if (!savedPlan || !savedItem) return;
    const value = inputNumber(savedValue);
    if (value === null || value < 0) {
      savedError = "Enter an amount of 0 or more.";
      return;
    }
    const body = planToBody(savedPlan);
    body.items![savedItemIndex].savedAmount = value;
    savedSaving = true;
    try {
      const plan = await httpPutBudgetPlan(savedPlan.id, body);
      budgetPlans = budgetPlans.map((p) => (p.id === plan.id ? plan : p));
      savedDialogOpen = false;
    } catch (error) {
      savedError = `It couldn't be saved (${errorMessage(error, "network error")}).`;
    } finally {
      savedSaving = false;
    }
  }

  function openDeleteModal(plan: BudgetPlan) {
    deletingPlan = plan;
    deleteModalOpen = true;
  }

  async function confirmDeletePlan() {
    if (!deletingPlan) return;
    deleteLoading = true;
    try {
      await httpDeleteBudgetPlan(deletingPlan.id);
      budgetPlans = budgetPlans.filter((p) => p.id !== deletingPlan!.id);
      deletingPlan = null;
    } catch (error) {
      notify(`The plan couldn't be deleted (${errorMessage(error, "network error")}).`);
    } finally {
      deleteLoading = false;
    }
  }
</script>

<div class="animate-fade-up flex flex-col gap-5">
  <!-- Phones: "Budget" with the month under it, and the plan on the right; both open a sheet. -->
  <header class="flex items-center justify-between gap-3 md:hidden">
    <div class="min-w-0">
      <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em]">Budget</h1>
      <button type="button" onclick={() => (monthSheetOpen = true)} class="-my-2 flex min-h-11 items-center gap-1 text-[13px] text-subtle">
        {monthName}{clock.isCurrent ? ` · day ${clock.elapsed} of ${clock.days}` : ` ${selectedMonth.slice(0, 4)}`}
        <ChevronDown class="h-3.5 w-3.5" aria-hidden="true" />
        <span class="sr-only">, change month</span>
      </button>
    </div>
    {#if selectedPlan}
      <button
        type="button"
        onclick={() => (planSheetOpen = true)}
        class="inline-flex h-11 max-w-[55%] shrink-0 items-center gap-1.5 rounded-md border border-control bg-panel px-3 text-sm font-semibold"
        aria-label="Plan: {selectedPlan.name}. Change plan"
      >
        <span class="truncate">{selectedPlan.isFavorite ? "★ " : ""}{selectedPlan.name}</span>
        <ChevronDown class="h-4 w-4 shrink-0 text-subtle" aria-hidden="true" />
      </button>
    {:else}
      <Button size="lg" href="/budget/new">New plan</Button>
    {/if}
  </header>

  <div class="max-md:hidden">
  <MonthHeader
    title="Budget"
    value={selectedMonth}
    onchange={handleMonthChange}
    subtitle={clock.isCurrent ? `day ${clock.elapsed} of ${clock.days}` : undefined}
  >
    {#snippet actions()}
      {#if selectedPlan}
        <Button variant="outline" size="lg" onclick={() => openEditModal(selectedPlan)}>Edit plan</Button>
      {/if}
      <Button size="lg" onclick={openModal}>New plan</Button>
    {/snippet}
  </MonthHeader>
  </div>

  <PickerSheet
    bind:open={monthSheetOpen}
    title="Month"
    options={phoneMonths}
    value={selectedMonth}
    onselect={handleMonthChange}
  />
  {#if selectedPlan}
    <PickerSheet
      bind:open={planSheetOpen}
      title="Plans"
      options={budgetPlans.map((p) => ({ value: p.id, label: p.name, note: p.isFavorite ? "Used on the Overview and projection" : undefined }))}
      value={selectedPlan.id}
      onselect={(id) => (selectedPlanId = id)}
    >
      {#snippet trailing(option)}
        {@const favorite = budgetPlans.find((p) => p.id === option.value)?.isFavorite ?? false}
        <button
          type="button"
          onclick={() => handleFavoritePlan(option.value)}
          class="grid h-12 w-12 shrink-0 place-items-center {favorite ? 'text-ink' : 'text-subtle'}"
          aria-label={favorite ? `${option.label} is the plan the Overview and projection use` : `Use ${option.label} on the Overview and projection`}
        >
          <Star class="h-5 w-5" fill={favorite ? "currentColor" : "none"} />
        </button>
      {/snippet}
      {#snippet footer()}
        <Button variant="outline" size="lg" href="/budget/{selectedPlan.id}/edit" class="h-12 w-full">Edit {selectedPlan.name}</Button>
        <Button size="lg" href="/budget/new" class="h-12 w-full">New plan</Button>
        <button
          type="button"
          onclick={() => { planSheetOpen = false; openDeleteModal(selectedPlan); }}
          class="min-h-11 text-sm font-semibold text-signal-text"
        >
          Delete {selectedPlan.name}
        </button>
      {/snippet}
    </PickerSheet>
  {/if}

  {#if budgetPlans.length === 0}
    <section class="rounded-[10px] border border-line bg-panel px-6 py-12 text-center">
      <h2 class="font-display text-xl font-semibold">No budget yet</h2>
      <p class="mx-auto mt-2 max-w-md text-subtle">
        A plan sets a monthly amount for each kind of spending, what you put aside for buffers and goals, and what's left to invest.
      </p>
      <Button size="lg" href="/budget/new" class="mt-5 md:hidden">Make a plan</Button>
      <Button size="lg" onclick={openModal} class="mt-5 hidden md:inline-flex">Make a plan</Button>
    </section>
  {:else if selectedPlan}
    <div class="flex flex-wrap items-center gap-2 max-md:hidden" role="group" aria-label="Plans">
      {#each budgetPlans as plan (plan.id)}
        {@const active = plan.id === selectedPlan.id}
        <div class="inline-flex items-center rounded-full border {active ? 'border-ink bg-ink text-canvas' : 'border-line bg-panel'}">
          <button
            type="button"
            class="h-10 rounded-l-full pr-1 pl-4 text-sm font-semibold {budgetPlans.length === 1 ? 'pr-2' : ''}"
            aria-pressed={active}
            onclick={() => (selectedPlanId = plan.id)}
          >
            {plan.name}
          </button>
          <button
            type="button"
            onclick={() => handleFavoritePlan(plan.id)}
            class="grid h-10 w-10 place-items-center rounded-r-full {active ? '' : 'text-subtle hover:text-ink'}"
            aria-label={plan.isFavorite ? `${plan.name} is the plan the Overview and projection use` : `Use ${plan.name} on the Overview and projection`}
            title={plan.isFavorite ? "Used on the Overview and projection" : "Use on the Overview and projection"}
          >
            <Star class="h-4 w-4" fill={plan.isFavorite ? "currentColor" : "none"} />
          </button>
        </div>
      {/each}
    </div>

    {#if planHealth && lines.length > 0}
      <section class="rounded-[10px] bg-nav p-4 text-nav-text md:hidden" aria-label="Left in the plan">
        <p class="text-[13px] text-nav-muted">{planLeft >= 0 ? (clock.isCurrent ? "Left in the plan" : "Left at the end") : "Over the plan"}</p>
        <p class="flex flex-wrap items-baseline gap-x-2.5">
          <span class="tabular font-display text-[40px] leading-tight font-semibold">{formatMoney(Math.abs(planLeft))}</span>
          <span class="tabular text-nav-muted">
            of {formatMoney(planHealth.totalBudget)}{#if planLeft > 0 && daysLeft > 0} · {formatMoney(planLeft / daysLeft)} a day{/if}
          </span>
        </p>
        <div class="relative mt-2.5 h-2.5 rounded bg-nav-rule" aria-hidden="true">
          <div class="h-full rounded {planLeft < 0 ? 'bg-signal' : 'bg-nav-accent'}" style="width: {Math.min(spentShare, 1) * 100}%"></div>
          {#if clock.isCurrent}
            <div class="absolute -top-1 h-[18px] w-0.5 bg-nav-text" style="left: {clock.progress * 100}%"></div>
          {/if}
        </div>
        <p class="mt-1.5 flex justify-between text-[13px] text-nav-muted">
          <span>{Math.round(spentShare * 100)}% spent</span>
          {#if clock.isCurrent}<span>{Math.round(clock.progress * 100)}% of month gone</span>{/if}
        </p>
      </section>
    {/if}

    <div class="grid items-start gap-5 max-lg:contents lg:grid-cols-[minmax(0,1fr)_340px]">
      <section class="rounded-[10px] border border-line bg-panel px-6 py-5 max-md:rounded-xl max-md:border-0 max-md:px-4 max-md:py-1.5" aria-labelledby="lines-title">
        {#if headline}
          <h2 id="lines-title" class="font-display text-[22px] leading-tight font-semibold tracking-[-0.01em] max-md:sr-only">{headline.title}</h2>
          <p class="mt-1 text-subtle max-md:hidden">{headline.sub}</p>
        {:else}
          <h2 id="lines-title" class="font-display text-[22px] font-semibold">Spending lines</h2>
          <p class="mt-1 text-subtle">This plan has no spending lines yet. Edit it to add some.</p>
        {/if}

        {#if lines.length > 0}
          <div class="mt-5 hidden grid-cols-[minmax(0,0.9fr)_minmax(0,1.2fr)_110px_120px] gap-4 border-b border-rule pb-2 text-[13px] font-medium text-subtle md:grid" aria-hidden="true">
            <span>Line</span>
            <span>Spent of plan{clock.isCurrent ? ` · tick is ${monthName.slice(0, 3)} ${clock.elapsed}` : ""}</span>
            <span class="text-right">Spent</span>
            <span class="text-right">Status</span>
          </div>
          <ul class="md:mt-0">
            {#each lines as line (line.id)}
              <li class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-1.5 border-t border-rule py-3 first:border-t-0 max-md:py-[11px] md:grid-cols-[minmax(0,0.9fr)_minmax(0,1.2fr)_110px_120px]">
                <span class="truncate font-medium">{line.name}</span>
                <span class="tabular text-right text-sm whitespace-nowrap md:hidden {line.over ? 'font-semibold text-signal-text' : 'text-subtle'}">
                  {formatMoney(line.spent, { bare: true })} of {formatMoney(line.budget, { bare: true })}{#if line.over}{` · +${formatMoney(line.spent - line.budget, { bare: true })}`}{/if}
                </span>
                <div
                  class="relative col-span-2 h-2 rounded bg-track md:col-span-1 md:h-2.5"
                  role="meter"
                  aria-label={line.name}
                  aria-valuemin={0}
                  aria-valuemax={line.budget}
                  aria-valuenow={line.spent}
                  aria-valuetext="{formatMoney(line.spent)} of {formatMoney(line.budget)}"
                >
                  <div class="h-full rounded {line.over ? 'bg-signal' : 'bg-data'}" style="width: {line.share * 100}%"></div>
                  {#if clock.isCurrent}
                    <div class="absolute -top-1 h-4 w-0.5 bg-ink md:h-[18px]" style="left: {clock.progress * 100}%" aria-hidden="true"></div>
                  {/if}
                </div>
                <span class="tabular hidden text-right text-sm md:block">{formatMoney(line.spent, { bare: true })} <span class="text-subtle">of {formatMoney(line.budget, { bare: true })}</span></span>
                <span class="text-sm max-md:hidden md:text-right {line.over ? 'font-semibold text-signal-text' : 'text-subtle'}">{line.status}</span>
              </li>
            {/each}
            {#if everythingElse > 0.5}
              <li class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-4 border-t border-rule py-3 max-md:py-[11px] max-md:text-sm max-md:text-subtle md:grid-cols-[minmax(0,0.9fr)_minmax(0,1.2fr)_110px_120px]">
                <span class="md:font-medium">Everything else</span>
                <span class="hidden text-sm text-subtle md:block">Spending outside these lines</span>
                <span class="tabular text-right text-sm">{formatMoney(everythingElse, { bare: true })}</span>
                <span class="hidden md:block"></span>
              </li>
            {/if}
          </ul>
        {/if}
      </section>

      <aside class="space-y-5 max-lg:order-last">
        <section class="rounded-[10px] bg-nav px-6 py-5 text-nav-text" aria-labelledby="pay-title">
          <h2 id="pay-title" class="font-medium">Where each month's pay goes</h2>
          {#if planHealth && planHealth.budgetIncome > 0}
            <p class="tabular mt-1 font-display text-[40px] leading-tight font-semibold tracking-[-0.02em]">{formatMoney(toInvest)}</p>
            <p class="text-sm text-nav-muted">
              {toInvest >= 0 ? "left to invest each month" : "more planned than earned each month"}{toInvest > 0 ? `, ${Math.round((toInvest / planHealth.budgetIncome) * 100)}% of income` : ""}
            </p>
            <dl class="mt-4 space-y-2 border-t border-nav-rule pt-3 text-sm">
              <div class="flex justify-between"><dt class="text-nav-muted">Income in this plan</dt><dd class="tabular">{formatMoney(planHealth.budgetIncome, { bare: true })}</dd></div>
              <div class="flex justify-between"><dt class="text-nav-muted">Spending lines</dt><dd class="tabular">{formatMoney(-planHealth.totalBudget, { bare: true })}</dd></div>
              <div class="flex justify-between"><dt class="text-nav-muted">Buffers and goals</dt><dd class="tabular">{formatMoney(-planHealth.setAside, { bare: true })}</dd></div>
              <div class="flex justify-between border-t border-nav-rule pt-2 font-semibold"><dt>To invest</dt><dd class="tabular">{formatMoney(toInvest, { bare: true })}</dd></div>
            </dl>
            {#if incomeItems.length > 0}
              <p class="mt-3 text-[13px] text-nav-muted">
                From {incomeItems.map((i) => lineName(i)).join(", ")}. The projection uses what's left to invest.
              </p>
            {/if}
          {:else}
            <p class="mt-2 text-sm text-nav-muted">Add your income to this plan to see what's left to invest each month.</p>
          {/if}
        </section>

        <div class="flex flex-wrap items-center justify-end gap-x-5 gap-y-2 max-md:hidden">
          <button type="button" onclick={() => openDeleteModal(selectedPlan)} class="text-sm font-semibold text-signal-text hover:underline">
            Delete {selectedPlan.name}
          </button>
        </div>
      </aside>
    </div>

    <section class="rounded-[10px] border border-line bg-panel px-6 py-5 max-md:border-0 max-md:bg-transparent max-md:p-0" aria-labelledby="funds-title">
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <h2 id="funds-title" class="font-display text-lg font-semibold max-md:text-xl">
          Put aside{planHealth && planHealth.setAside > 0 ? ` · ${formatMoney(planHealth.setAside)} / month` : ""}
        </h2>
        <button type="button" onclick={() => openEditModal(selectedPlan)} class="hidden text-sm font-semibold text-data hover:text-ink md:inline">Add a buffer fund or goal</button>
        <a href="/budget/{selectedPlan.id}/edit" class="text-sm font-semibold text-data hover:text-ink md:hidden" aria-label="Add a buffer fund or goal">Add</a>
      </div>
      {#if fundItems.length === 0}
        <p class="mt-2 text-sm text-subtle">
          A buffer fund fills up for costs that come back (repairs, dental). A goal saves toward something by a date.
        </p>
      {:else}
        <ul class="mt-3 grid grid-cols-2 gap-2.5 md:mt-4 md:gap-4 xl:grid-cols-4">
          {#each fundItems as item (item.id)}
            {@const target = item.targetAmount ?? 0}
            {@const share = target > 0 ? Math.min(item.savedAmount / target, 1) : 0}
            {@const full = target > 0 && item.savedAmount >= target}
            <!-- Phones: the whole card is the button to update what's saved. -->
            <li class="md:hidden">
              <button
                type="button"
                onclick={() => openSavedDialog(selectedPlan, item)}
                class="flex h-full w-full flex-col gap-1.5 rounded-xl bg-panel p-3 text-left active:bg-panel-2"
                aria-label="{item.name}: {formatMoney(item.savedAmount)} saved of {formatMoney(target)}. Update what's saved"
              >
                <span class="text-[13px] text-subtle">
                  {item.kind === "goal" ? (item.targetDate ? `Goal · ${formatTargetMonth(item.targetDate)}` : "Goal") : "Buffer fund"}
                </span>
                <span class="leading-tight font-semibold">{item.name}</span>
                <span class="h-1.5 w-full rounded-sm bg-track" aria-hidden="true">
                  <span class="block h-full rounded-sm {full ? 'bg-ink' : 'bg-data'}" style="width: {share * 100}%"></span>
                </span>
                <span class="tabular text-[13px]">{formatMoney(item.savedAmount, { bare: true })} of {formatMoney(target, { bare: true })}{full ? " · full" : ""}</span>
                <span class="text-[13px] font-semibold">{full ? (item.kind === "goal" ? "Saved" : "Paused") : `+${formatMoney(item.setAside, { bare: true })} / month`}</span>
              </button>
            </li>
            <li class="flex min-w-0 flex-col rounded-md border border-line bg-panel-2 p-4 max-md:hidden">
              <span class="text-[13px] font-medium text-subtle">{item.kind === "goal" ? "Savings goal" : "Buffer fund"}</span>
              <span class="mt-0.5 font-semibold">{item.name}</span>
              <span class="tabular mt-1 text-sm">{formatMoney(item.savedAmount, { bare: true })} of {formatMoney(target, { bare: true })}
                <span class="text-subtle">· {item.kind === "goal" ? (item.targetDate ? `by ${formatTargetMonth(item.targetDate)}` : "no date") : full ? "full" : "ongoing"}</span>
              </span>
              <div class="mt-2 h-2 rounded bg-track" aria-hidden="true">
                <div class="h-full rounded {full ? 'bg-ink' : 'bg-data'}" style="width: {share * 100}%"></div>
              </div>
              <div class="mt-3 flex items-center justify-between gap-2 text-sm">
                <span class="text-subtle">{full ? (item.kind === "goal" ? "Saved" : "Paused, fund is full") : `+${formatMoney(item.setAside)} / month`}</span>
                <button type="button" onclick={() => openSavedDialog(selectedPlan, item)} class="font-semibold text-data hover:text-ink">Update saved</button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>

<!-- Delete confirmation modal -->
<DeleteModal
  bind:open={deleteModalOpen}
  title="Delete this plan"
  description={deletingPlan ? `"${deletingPlan.name}" will be permanently removed.` : undefined}
  onconfirm={confirmDeletePlan}
  loading={deleteLoading}
/>

<!-- Desktop edit modal (portaled via bits-ui Dialog so transforms don't clip it) -->
<Dialog.Root bind:open={showModal} onOpenChange={(v) => { if (!v) editingPlan = null; }}>
  <Dialog.Content class="max-w-2xl flex flex-col max-h-[85vh] p-0" showCloseButton={false}>
    <Dialog.Header class="flex-row items-center justify-between border-b border-rule px-6 py-4 shrink-0">
      <Dialog.Title>{editingPlan ? `Edit ${editingPlan.name}` : "New plan"}</Dialog.Title>
      <Dialog.Close class="rounded-md p-1 text-subtle transition-colors hover:bg-panel-2 hover:text-ink">
        <X class="h-4 w-4" />
        <span class="sr-only">Close</span>
      </Dialog.Close>
    </Dialog.Header>
    <div class="overflow-y-auto flex-1 px-6 py-5">
      {#if editingPlan}
        <BudgetPlanForm
          categories={allCategories}
          editPlan={editingPlan}
          hideActions
          bind:submitFn={modalSubmitFn}
          bind:isSubmitting={modalSubmitting}
          onupdated={handlePlanUpdated}
        />
      {:else}
        <BudgetPlanForm
          categories={allCategories}
          hideActions
          bind:submitFn={modalSubmitFn}
          bind:isSubmitting={modalSubmitting}
          oncreated={handlePlanCreated}
        />
      {/if}
    </div>
    <Dialog.Footer class="border-t border-rule px-6 py-4 shrink-0">
      <Button variant="outline" onclick={closeModal}>Cancel</Button>
      <Button onclick={() => modalSubmitFn?.()} disabled={modalSubmitting}>
        {modalSubmitting ? (editingPlan ? "Saving…" : "Creating…") : (editingPlan ? "Save changes" : "Create plan")}
      </Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>


<!-- Update the amount saved in a buffer fund or savings goal -->
<Dialog.Root bind:open={savedDialogOpen}>
  <Dialog.Content class="max-w-sm">
    <Dialog.Header>
      <Dialog.Title>Update {savedItem?.name ?? ""}</Dialog.Title>
      <Dialog.Description>
        {#if savedItem?.kind === "buffer"}
          How much is in this fund now? Lower it when you use some of it, raise it when you put money in.
        {:else}
          How much have you put aside for this so far?
        {/if}
      </Dialog.Description>
    </Dialog.Header>
    <form
      class="space-y-3"
      onsubmit={(event) => {
        event.preventDefault();
        saveSavedAmount();
      }}
    >
      <label class="block space-y-1.5 text-sm font-medium">
        Saved so far
        <Input bind:value={savedValue} type="number" min="0" step="0.01" />
      </label>
      {#if savedItem?.targetAmount}
        <p class="text-[13px] text-subtle">Target: {formatMoney(savedItem.targetAmount)}</p>
      {/if}
      {#if savedError}
        <p class="text-sm font-semibold text-signal-text">{savedError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (savedDialogOpen = false)}>Cancel</Button>
        <Button type="submit" disabled={savedSaving}>{savedSaving ? "Saving…" : "Save"}</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
