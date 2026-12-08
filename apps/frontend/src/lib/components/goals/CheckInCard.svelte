<svelte:options runes={true} />

<script lang="ts">
  /**
   * This month's check-in: for each goal still waiting for an answer, "did you put $800 aside for
   * MacBook Pro?". Yes adds the amount, another amount adds that, "Not this month" adds nothing.
   * Each answer goes to the server, which returns the goal; `onchange` hands it back.
   */
  import type { Goal } from "@finance-app/shared-types";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { httpPutGoalCheckIn } from "#lib/requests/goals.ts";
  import { currentMonthName, needsCheckIn } from "#lib/utils/goals.ts";
  import { formatMoney } from "#lib/utils/money.ts";
  import { inputNumber, type NumberInputValue } from "#lib/utils/number-input.ts";
  import { errorMessage, notify } from "#lib/stores/notifications.ts";

  let { goals, onchange }: { goals: Goal[]; onchange: (goal: Goal) => void } = $props();

  const pending = $derived(goals.filter(needsCheckIn));
  const month = currentMonthName();

  let busy = $state<string | null>(null);
  /** The goal whose "Another amount" field is open, and what is typed in it. */
  let otherFor = $state<string | null>(null);
  let otherValue = $state<NumberInputValue>("");

  async function answer(goal: Goal, amount: number) {
    busy = goal.id;
    try {
      const updated = await httpPutGoalCheckIn(goal.id, { amount });
      otherFor = null;
      onchange(updated);
      if (updated.status === "done") notify(`${updated.name}: goal reached.`, "success");
      else if (updated.status === "full") notify(`${updated.name} is full.`, "success");
    } catch (error) {
      notify(`That couldn't be saved (${errorMessage(error, "network error")}).`);
    } finally {
      busy = null;
    }
  }

  function openOther(goal: Goal) {
    otherFor = goal.id;
    otherValue = "";
  }

  function submitOther(event: SubmitEvent, goal: Goal) {
    event.preventDefault();
    const amount = inputNumber(otherValue);
    if (amount === null || amount < 0) {
      notify("Enter an amount of 0 or more.");
      return;
    }
    answer(goal, amount);
  }
</script>

{#if pending.length > 0}
  <section class="rounded-[10px] border border-line bg-panel px-5 py-4 max-md:px-4" aria-labelledby="check-in-title">
    <h2 id="check-in-title" class="font-display text-lg font-semibold">{month} check-in</h2>
    <p class="text-sm text-subtle">Did you put this money aside this month?</p>
    <ul class="mt-2 divide-y divide-rule">
      {#each pending as goal (goal.id)}
        <li class="flex flex-wrap items-center gap-x-4 gap-y-2 py-3">
          <p class="min-w-0 flex-1 basis-56">
            <span class="font-semibold">{goal.name}</span>
            <span class="tabular block text-[13px] text-subtle">
              {formatMoney(goal.savedAmount, { bare: true })} of {formatMoney(goal.targetAmount, { bare: true })} saved
            </span>
          </p>
          {#if otherFor === goal.id}
            <form class="flex flex-wrap items-center gap-2" onsubmit={(event) => submitOther(event, goal)}>
              <label class="sr-only" for="check-in-{goal.id}">Amount put aside for {goal.name}</label>
              <!-- svelte-ignore a11y_autofocus -->
              <Input id="check-in-{goal.id}" bind:value={otherValue} type="number" min="0" step="0.01" placeholder="Amount" class="h-10 w-32" autofocus />
              <Button type="submit" disabled={busy === goal.id}>Save</Button>
              <Button type="button" variant="ghost" onclick={() => (otherFor = null)}>Cancel</Button>
            </form>
          {:else}
            <div class="grid w-full grid-cols-2 gap-2 sm:flex sm:w-auto">
              <Button onclick={() => answer(goal, goal.monthlyNeed)} disabled={busy === goal.id}>
                Yes, {formatMoney(goal.monthlyNeed)}
              </Button>
              <Button variant="outline" onclick={() => openOther(goal)} disabled={busy === goal.id}>Another amount</Button>
              <Button variant="ghost" onclick={() => answer(goal, 0)} disabled={busy === goal.id} class="max-sm:col-span-2">Not this month</Button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}
