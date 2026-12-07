<svelte:options runes={true} />

<script lang="ts">
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { Card, CardContent, CardHeader, CardTitle, CardDescription } from "#lib/components/ui/card/index.ts";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { emptyBankState, emptyFinanceState, getEffectiveFinanceView } from "#lib/utils/finance-view.ts";
  import { httpDeleteBudgetPlan, httpPutBudgetPlan, httpPutBudgetPlanFavorite } from "#lib/requests/budget.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import BudgetPlanForm from "#lib/components/BudgetPlanForm.svelte";
  import DeleteModal from "#lib/components/DeleteModal.svelte";
  import * as Dialog from "#lib/components/ui/dialog/index.ts";
  import BudgetBarChart from "#lib/components/BudgetBarChart.svelte";
  import BudgetDonutChart from "#lib/components/BudgetDonutChart.svelte";
  import MonthNavigation from "#lib/components/home/MonthNavigation.svelte";
  import type { BudgetPlan, BudgetPlanItem } from "@finance-app/shared-types";
  import {
    periodLabel,
    itemProgress,
    buildCurrentMonthCosts,
    buildPlanHealth,
    formatTargetMonth,
    isFundItem,
    isSpendingItem,
    planToBody,
    type CostItem,
  } from "#lib/utils/budget.ts";
  import { formatCurrency } from "#lib/utils/format.ts";
  import { getMonthKey } from "#lib/utils/date.ts";
  import { Star, Pencil, Trash2, X } from "lucide-svelte";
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

  // What fraction of the month has elapsed (0–100), only meaningful for current month
  const monthProgressPct = $derived.by(() => {
    if (!isCurrentMonth) return null;
    const today = new Date();
    const daysInMonth = new Date(today.getFullYear(), today.getMonth() + 1, 0).getDate();
    return Math.round((today.getDate() / daysInMonth) * 100);
  });

  function handleMonthChange(month: string) {
    const params = new URLSearchParams(page.url.search);
    params.set("month", month);
    goto(`?${params}`, { reset: false });
  }

  const planHealth = $derived(selectedPlan ? buildPlanHealth(selectedPlan, currentMonthCosts) : null);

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
  let savedValue = $state("");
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
    const value = Number(savedValue);
    if (savedValue.trim() === "" || !Number.isFinite(value) || value < 0) {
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

<div class="animate-fade-up space-y-4 lg:space-y-6">
  <!-- Month navigation -->
  <MonthNavigation value={selectedMonth} onchange={handleMonthChange} />

  <!-- Budget comparison charts -->
  {#if budgetPlans.length > 0}
    {#if budgetPlans.length > 1}
      <div class="flex flex-wrap gap-2">
        {#each budgetPlans as plan (plan.id)}
          <button
            onclick={() => (selectedPlanId = plan.id)}
            class="rounded-full px-3.5 py-1 text-sm font-medium transition-colors {selectedPlanId === plan.id
              ? 'bg-[#1c2030] text-slate-100'
              : 'text-slate-500 hover:bg-[#1c2030] hover:text-slate-300'}"
          >
            {plan.name}
          </button>
        {/each}
      </div>
    {/if}

    <!-- Plan health summary -->
    {#if planHealth}
      <div class="flex flex-wrap items-center gap-x-4 gap-y-1 rounded-xl border border-[#252a3a] bg-[#13161e] px-4 py-2.5 text-sm shadow-sm">
        <span class="text-slate-400">
          <span class="{planHealth.totalSpent > planHealth.totalBudget ? 'text-rose-400' : 'text-slate-200'} font-medium">
            {formatCurrency(planHealth.totalSpent)}
          </span>
          <span class="text-slate-600"> / </span>
          {formatCurrency(planHealth.totalBudget)} budgeted
        </span>
        {#if planHealth.setAside > 0}
          <span class="text-slate-500">·</span>
          <span class="text-sky-300">{formatCurrency(planHealth.setAside)} set aside</span>
        {/if}
        {#if planHealth.budgetIncome > 0}
          {@const net = planHealth.budgetIncome - planHealth.totalBudget - planHealth.setAside}
          <span class="text-slate-500">·</span>
          <span class="{net >= 0 ? 'text-emerald-400' : 'text-rose-400'}">
            {net >= 0 ? "+" : ""}{formatCurrency(net)}/mo net
          </span>
        {/if}
        {#if planHealth.totalBudget === 0}
          <!-- Only funds and goals: no spending limits to be over. -->
        {:else if planHealth.overCount > 0}
          <span class="text-rose-400">{planHealth.overCount} categor{planHealth.overCount === 1 ? "y" : "ies"} over</span>
        {:else}
          <span class="text-emerald-400">All categories on track</span>
        {/if}
        {#if isCurrentMonth && monthProgressPct !== null}
          <span class="ml-auto text-slate-500 text-xs">{monthProgressPct}% through the month</span>
        {/if}
      </div>
    {/if}

    <div class="grid grid-cols-1 gap-4 lg:grid-cols-3">
      <div class="lg:col-span-2">
        <BudgetBarChart {selectedPlan} costs={currentMonthCosts} />
      </div>
      <BudgetDonutChart {selectedPlan} costs={currentMonthCosts} />
    </div>
  {/if}

  <!-- Budget plans section -->
  <Card>
    <CardHeader>
      <div class="flex items-center justify-between">
        <div>
          <CardTitle>Budget plans</CardTitle>
          <CardDescription class="mt-1">Named budgets with category spending limits.</CardDescription>
        </div>
        <!-- Desktop: open modal -->
        <Button onclick={openModal} class="hidden gap-1.5 md:inline-flex">+ New budget</Button>
      </div>
    </CardHeader>
    <CardContent>
      {#if budgetPlans.length === 0}
        <p class="py-8 text-center text-sm text-slate-500">
          No budget plans yet.
          <a href="/budget/new" class="text-slate-300 underline underline-offset-2 hover:text-white md:hidden">
            Create your first budget →
          </a>
          <button
            onclick={openModal}
            class="hidden text-slate-300 underline underline-offset-2 hover:text-white md:inline"
          >
            Create your first budget →
          </button>
        </p>
      {:else}
        <div class="space-y-4">
          {#each budgetPlans as plan (plan.id)}
            <div class="rounded-xl border border-[#252a3a] bg-[#13161e] p-4 space-y-3">
              <!-- Plan header -->
              <div class="flex items-center justify-between">
                <div class="flex items-center gap-2">
                  <h3 class="font-semibold text-slate-200">{plan.name}</h3>
                  {#if plan.isFavorite}
                    <span class="text-xs text-amber-400 font-medium">default</span>
                  {/if}
                </div>
                <div class="flex items-center gap-1.5">
                  <!-- Star / favorite -->
                  <button
                    onclick={() => handleFavoritePlan(plan.id)}
                    class="flex items-center justify-center rounded-md p-1.5 transition-colors {plan.isFavorite ? 'text-amber-400 hover:text-amber-300' : 'text-slate-600 hover:text-amber-400 hover:bg-slate-800'}"
                    aria-label={plan.isFavorite ? "Remove as default" : "Set as default for projection"}
                    title={plan.isFavorite ? "Default for projection" : "Set as default for projection"}
                  >
                    <Star class="h-4 w-4" fill={plan.isFavorite ? "currentColor" : "none"} />
                  </button>

                  <!-- Edit — mobile navigates, desktop opens modal -->
                  <Button
                    href="/budget/{plan.id}/edit"
                    variant="outline"
                    size="sm"
                    class="md:hidden gap-1.5"
                  >
                    <Pencil class="h-3.5 w-3.5" />
                    Edit
                  </Button>
                  <Button
                    onclick={() => openEditModal(plan)}
                    variant="outline"
                    size="sm"
                    class="hidden md:inline-flex gap-1.5"
                  >
                    <Pencil class="h-3.5 w-3.5" />
                    Edit
                  </Button>

                  <!-- Delete -->
                  <Button
                    onclick={() => openDeleteModal(plan)}
                    variant="destructive"
                    size="sm"
                    class="gap-1.5"
                  >
                    <Trash2 class="h-3.5 w-3.5" />
                    Delete
                  </Button>
                </div>
              </div>

              <!-- Items -->
              {#if plan.items.length === 0}
                <p class="text-sm text-slate-600">No category limits set.</p>
              {:else}
                {@const planIncomeItems = plan.items.filter((i) => isSpendingItem(i) && i.flow === "income")}
                {@const planExpenseItems = plan.items.filter((i) => isSpendingItem(i) && (i.flow ?? "expense") === "expense")}
                {@const planFundItems = plan.items.filter(isFundItem)}

                <!-- Income items -->
                {#if planIncomeItems.length > 0}
                  <div class="space-y-2">
                    <p class="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-emerald-500">
                      <span class="h-1 w-1 rounded-full bg-emerald-400"></span>Income
                    </p>
                    {#each planIncomeItems as item (item.id)}
                      <div class="flex items-center justify-between text-sm">
                        <span class="text-slate-300">
                          {item.subCategoryName ?? item.categoryName ?? "General"}
                        </span>
                        <span class="text-emerald-400 font-medium">
                          +{formatCurrency(item.amount)}
                          <span class="ml-1 text-xs text-slate-500">{periodLabel(item.period)}</span>
                        </span>
                      </div>
                    {/each}
                  </div>
                {/if}

                <!-- Expense items with progress bars -->
                {#if planExpenseItems.length > 0}
                  <div class="space-y-3 {planIncomeItems.length > 0 ? 'pt-1' : ''}">
                    {#if planIncomeItems.length > 0}
                      <p class="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-rose-400">
                        <span class="h-1 w-1 rounded-full bg-rose-400"></span>Expenses
                      </p>
                    {/if}
                    {#each planExpenseItems as item (item.id)}
                      {@const { spent, monthly, pct, over, remaining } = itemProgress(item, currentMonthCosts)}
                      <div class="space-y-1.5">
                        <div class="flex items-center justify-between text-sm">
                          <span class="text-slate-300">
                            {item.subCategoryName ?? item.categoryName ?? "General"}
                          </span>
                          <div class="flex items-baseline gap-2 shrink-0">
                            <span class="text-slate-400">
                              {formatCurrency(spent)}
                              <span class="text-slate-600">/</span>
                              {formatCurrency(item.amount)}
                              <span class="ml-1 text-xs text-slate-500">{periodLabel(item.period)}</span>
                            </span>
                            {#if over}
                              <span class="text-xs text-rose-400">{formatCurrency(Math.abs(remaining))} over</span>
                            {:else if pct >= 75}
                              <span class="text-xs text-amber-400">{formatCurrency(remaining)} left</span>
                            {:else}
                              <span class="text-xs text-slate-600">{formatCurrency(remaining)} left</span>
                            {/if}
                          </div>
                        </div>
                        <div class="relative h-1.5 w-full rounded-full bg-[#1c2030]">
                          <div
                            class="h-1.5 rounded-full transition-all {over
                              ? 'bg-rose-500'
                              : pct >= 80
                                ? 'bg-amber-400'
                                : 'bg-emerald-500'}"
                            style="width: {pct}%"
                          ></div>
                          {#if isCurrentMonth && monthProgressPct !== null && monthProgressPct > 0 && monthProgressPct < 100}
                            <div
                              class="absolute top-0 bottom-0 w-px rounded-full bg-slate-400/50"
                              style="left: calc({monthProgressPct}% - 0.5px)"
                              title="{monthProgressPct}% of the month elapsed"
                            ></div>
                          {/if}
                        </div>
                      </div>
                    {/each}
                  </div>
                {/if}

                <!-- Buffer funds and savings goals -->
                {#if planFundItems.length > 0}
                  <div class="space-y-3 {planIncomeItems.length + planExpenseItems.length > 0 ? 'pt-1' : ''}">
                    <p class="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-sky-400">
                      <span class="h-1 w-1 rounded-full bg-sky-400"></span>Funds & goals
                    </p>
                    {#each planFundItems as item (item.id)}
                      {@const target = item.targetAmount ?? 0}
                      {@const pct = target > 0 ? Math.min((item.savedAmount / target) * 100, 100) : 0}
                      {@const full = target > 0 && item.savedAmount >= target}
                      <div class="space-y-1.5">
                        <div class="flex items-center justify-between gap-2 text-sm">
                          <span class="min-w-0 truncate text-slate-300">
                            {item.name}
                            <span class="ml-1 text-xs text-slate-500">
                              {item.kind === "goal" ? `goal · by ${item.targetDate ? formatTargetMonth(item.targetDate) : "?"}` : "buffer"}
                            </span>
                          </span>
                          <div class="flex items-baseline gap-2 shrink-0">
                            <span class="text-slate-400">
                              {formatCurrency(item.savedAmount)}
                              <span class="text-slate-600">/</span>
                              {formatCurrency(target)}
                            </span>
                            {#if full}
                              <span class="text-xs text-emerald-400">{item.kind === "goal" ? "saved" : "full"}</span>
                            {:else}
                              <span class="text-xs text-sky-300">+{formatCurrency(item.setAside)} / mo</span>
                            {/if}
                            <button
                              onclick={() => openSavedDialog(plan, item)}
                              class="text-xs text-slate-500 underline underline-offset-2 hover:text-slate-200"
                            >
                              Update
                            </button>
                          </div>
                        </div>
                        <div class="h-1.5 w-full rounded-full bg-[#1c2030]">
                          <div
                            class="h-1.5 rounded-full transition-all {full ? 'bg-emerald-500' : item.kind === 'goal' ? 'bg-violet-400' : 'bg-sky-400'}"
                            style="width: {pct}%"
                          ></div>
                        </div>
                      </div>
                    {/each}
                  </div>
                {/if}
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </CardContent>
  </Card>
</div>

<!-- Delete confirmation modal -->
<DeleteModal
  bind:open={deleteModalOpen}
  title="Delete budget plan"
  description={deletingPlan ? `"${deletingPlan.name}" will be permanently removed.` : undefined}
  onconfirm={confirmDeletePlan}
  loading={deleteLoading}
/>

<!-- Desktop edit modal (portaled via bits-ui Dialog so transforms don't clip it) -->
<Dialog.Root bind:open={showModal} onOpenChange={(v) => { if (!v) editingPlan = null; }}>
  <Dialog.Content class="max-w-2xl flex flex-col max-h-[85vh] p-0" showCloseButton={false}>
    <Dialog.Header class="flex-row items-center justify-between border-b border-[#252a3a] px-6 py-4 shrink-0">
      <Dialog.Title>{editingPlan ? "Edit budget" : "New budget"}</Dialog.Title>
      <Dialog.Close class="rounded-md p-1 text-slate-400 transition-colors hover:bg-slate-800 hover:text-slate-100">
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
    <Dialog.Footer class="border-t border-[#252a3a] px-6 py-4 shrink-0">
      <Button variant="outline" onclick={closeModal}>Cancel</Button>
      <Button onclick={() => modalSubmitFn?.()} disabled={modalSubmitting}>
        {modalSubmitting ? (editingPlan ? "Saving…" : "Creating…") : (editingPlan ? "Save changes" : "Create budget")}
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
      <label class="block space-y-1.5 text-sm text-slate-300">
        Saved so far
        <Input bind:value={savedValue} type="number" min="0" step="0.01" />
      </label>
      {#if savedItem?.targetAmount}
        <p class="text-xs text-slate-500">Target: {formatCurrency(savedItem.targetAmount)}</p>
      {/if}
      {#if savedError}
        <p class="text-sm text-rose-400">{savedError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (savedDialogOpen = false)}>Cancel</Button>
        <Button type="submit" disabled={savedSaving}>{savedSaving ? "Saving…" : "Save"}</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
