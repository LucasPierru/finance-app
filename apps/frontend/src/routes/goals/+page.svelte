<svelte:options runes={true} />

<script lang="ts">
  import { page } from "$app/state";
  import type { Goal } from "@finance-app/shared-types";
  import { Button } from "#lib/components/ui/button/index.ts";
  import BudgetSwitch from "#lib/components/shell/BudgetSwitch.svelte";
  import CheckInCard from "#lib/components/goals/CheckInCard.svelte";
  import GoalDialog from "#lib/components/goals/GoalDialog.svelte";
  import { formatTargetMonth } from "#lib/utils/budget.ts";
  import { currentMonthName, goalsBudgetTotal, kindLabel, shortMonth } from "#lib/utils/goals.ts";
  import { formatMoney } from "#lib/utils/money.ts";

  /** null when the goals couldn't be loaded. */
  let goals = $state<Goal[] | null>(page.data.goals ?? null);

  const active = $derived((goals ?? []).filter((g) => g.status === "active"));
  const full = $derived((goals ?? []).filter((g) => g.status === "full"));
  const done = $derived((goals ?? []).filter((g) => g.status === "done"));
  const budgetTotal = $derived(goalsBudgetTotal(goals ?? []));
  const month = currentMonthName();

  let dialogOpen = $state(false);
  let editing = $state<Goal | null>(null);

  function openNew() {
    editing = null;
    dialogOpen = true;
  }

  function openEdit(goal: Goal) {
    editing = goal;
    dialogOpen = true;
  }

  function upsert(goal: Goal) {
    const list = goals ?? [];
    goals = list.some((g) => g.id === goal.id) ? list.map((g) => (g.id === goal.id ? goal : g)) : [...list, goal];
  }

  function remove(id: string) {
    goals = (goals ?? []).filter((g) => g.id !== id);
  }

  function monthLine(goal: Goal): string {
    if (goal.status === "done") return goal.thisMonth ? `Reached in ${month}` : "Reached";
    if (goal.status === "full") return "Full, paused until you use some";
    if (goal.thisMonth === null) return `${formatMoney(goal.monthlyNeed)} to put aside in ${month}`;
    if (goal.thisMonth === 0) return `Nothing put aside in ${month}`;
    return `${formatMoney(goal.thisMonth)} put aside in ${month}`;
  }

  function history(goal: Goal): string {
    return goal.checkIns
      .slice(0, 4)
      .map((c) => `${shortMonth(c.month)} ${c.amount > 0 ? `+${formatMoney(c.amount, { bare: true })}` : "skipped"}`)
      .join(" · ");
  }
</script>

{#snippet goalCard(goal: Goal)}
  {@const share = Math.min(goal.savedAmount / goal.targetAmount, 1)}
  <li>
    <button
      type="button"
      onclick={() => openEdit(goal)}
      class="flex h-full w-full flex-col gap-1.5 rounded-[10px] border border-line bg-panel p-4 text-left hover:bg-panel-2 active:bg-panel-2"
      aria-label="{goal.name}: {formatMoney(goal.savedAmount)} saved of {formatMoney(goal.targetAmount)}. Edit"
    >
      <span class="text-[13px] text-subtle">
        {kindLabel(goal.kind)}{goal.kind === "goal" && goal.targetDate ? ` · by ${formatTargetMonth(goal.targetDate)}` : ""}{goal.kind === "buffer" && goal.monthlyAmount ? ` · ${formatMoney(goal.monthlyAmount)} / month` : ""}
      </span>
      <span class="font-display text-lg leading-tight font-semibold">{goal.name}</span>
      <span class="mt-1 h-2 w-full rounded bg-track" aria-hidden="true">
        <span class="block h-full rounded {goal.status === 'active' ? 'bg-data' : 'bg-ink'}" style="width: {share * 100}%"></span>
      </span>
      <span class="tabular text-sm">
        {formatMoney(goal.savedAmount, { bare: true })} of {formatMoney(goal.targetAmount, { bare: true })}
        <span class="text-subtle">· {Math.round(share * 100)}%</span>
      </span>
      <span class="text-sm font-semibold">{monthLine(goal)}</span>
      {#if goal.checkIns.length > 0}
        <span class="tabular text-[13px] text-subtle">{history(goal)}</span>
      {/if}
      {#if !goal.countsInBudget && goal.status === "active"}
        <span class="text-[13px] text-subtle">Not counted in the budget</span>
      {/if}
    </button>
  </li>
{/snippet}

{#snippet section(title: string, list: Goal[], note?: string)}
  {#if list.length > 0}
    <section class="space-y-3" aria-label={title}>
      <div>
        <h2 class="font-display text-lg font-semibold">{title}</h2>
        {#if note}<p class="text-sm text-subtle">{note}</p>{/if}
      </div>
      <ul class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
        {#each list as goal (goal.id)}{@render goalCard(goal)}{/each}
      </ul>
    </section>
  {/if}
{/snippet}

<div class="animate-fade-up flex flex-col gap-5">
  <BudgetSwitch current="goals" />
  <header class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] md:text-[32px]">Goals</h1>
      <p class="text-sm text-subtle">
        {#if budgetTotal > 0}
          Your budget puts {formatMoney(budgetTotal)} aside for these in {month}.
        {:else}
          Buffer funds and savings goals, shared by all your budget plans.
        {/if}
      </p>
    </div>
    {#if goals !== null}
      <Button size="lg" onclick={openNew}>New goal</Button>
    {/if}
  </header>

  {#if goals === null}
    <p class="rounded-[10px] border border-line bg-panel px-5 py-4 text-sm text-subtle">Your goals couldn't be loaded. Reload the page to try again.</p>
  {:else if goals.length === 0}
    <section class="rounded-[10px] border border-line bg-panel px-6 py-12 text-center">
      <h2 class="font-display text-xl font-semibold">No goals yet</h2>
      <p class="mx-auto mt-2 max-w-md text-subtle">
        A savings goal works out what to put aside each month to have the money by a date. A buffer fund fills up for costs that come back, like repairs. Each month, Runway asks whether you put the money aside.
      </p>
      <Button size="lg" onclick={openNew} class="mt-5">Add a goal</Button>
    </section>
  {:else}
    <CheckInCard goals={goals} onchange={upsert} />
    {@render section("In progress", active)}
    {@render section("Full", full, "Buffer funds that are full. Used some? Open it and lower what's saved, and it starts filling up again.")}
    {@render section("Done", done, "Goals you reached. Delete one when you no longer need it.")}
  {/if}
</div>

<GoalDialog bind:open={dialogOpen} goal={editing} onsaved={upsert} ondeleted={remove} />
