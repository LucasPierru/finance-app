<svelte:options runes={true} />

<script lang="ts">
  /**
   * Creates or edits a buffer fund or savings goal. On phones the dialog docks at the bottom
   * (see app.css). `onsaved` gets the goal the server returned; `ondeleted` its id.
   */
  import type { Goal, GoalKind, SaveGoalBody } from "@finance-app/shared-types";
  import * as Dialog from "#lib/components/ui/dialog/index.ts";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { Checkbox } from "#lib/components/ui/checkbox/index.ts";
  import { httpDeleteGoal, httpPostGoal, httpPutGoal } from "#lib/requests/goals.ts";
  import { previewNeed } from "#lib/utils/goals.ts";
  import { formatMoney } from "#lib/utils/money.ts";
  import { inputNumber, type NumberInputValue } from "#lib/utils/number-input.ts";
  import { errorMessage } from "#lib/stores/notifications.ts";

  let {
    open = $bindable(false),
    goal = null,
    onsaved,
    ondeleted,
  }: {
    open?: boolean;
    /** The goal to edit; null to create one. */
    goal?: Goal | null;
    onsaved: (goal: Goal) => void;
    ondeleted: (id: string) => void;
  } = $props();

  let kind = $state<GoalKind>("goal");
  let name = $state("");
  let target = $state<NumberInputValue>("");
  let saved = $state<NumberInputValue>("");
  let monthly = $state<NumberInputValue>("");
  let targetMonth = $state("");
  let countsInBudget = $state(true);
  let error = $state<string | null>(null);
  let saving = $state(false);
  let confirmingDelete = $state(false);

  // Fill the fields each time the dialog opens.
  $effect(() => {
    if (!open) return;
    kind = goal?.kind ?? "goal";
    name = goal?.name ?? "";
    target = goal ? String(goal.targetAmount) : "";
    saved = goal && goal.savedAmount > 0 ? String(goal.savedAmount) : "";
    monthly = goal?.monthlyAmount != null ? String(goal.monthlyAmount) : "";
    targetMonth = goal?.targetDate?.slice(0, 7) ?? "";
    countsInBudget = goal?.countsInBudget ?? true;
    error = null;
    confirmingDelete = false;
  });

  const preview = $derived.by(() => {
    const t = inputNumber(target) ?? 0;
    if (t <= 0) return null;
    if (kind === "goal" && !targetMonth) return null;
    if (kind === "buffer" && !(inputNumber(monthly) ?? 0)) return null;
    // Like the server: this month's need comes from what was saved before this month's check-in.
    const savedBefore = Math.max((inputNumber(saved) ?? 0) - (goal?.thisMonth ?? 0), 0);
    return previewNeed(kind, inputNumber(monthly) ?? 0, t, savedBefore, targetMonth);
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const body: SaveGoalBody = {
      kind,
      name,
      targetAmount: inputNumber(target) ?? undefined,
      savedAmount: inputNumber(saved) ?? 0,
      monthlyAmount: kind === "buffer" ? inputNumber(monthly) : null,
      targetDate: kind === "goal" ? targetMonth || null : null,
      countsInBudget,
    };
    saving = true;
    error = null;
    try {
      const result = goal ? await httpPutGoal(goal.id, body) : await httpPostGoal(body);
      onsaved(result);
      open = false;
    } catch (err) {
      error = errorMessage(err, "It couldn't be saved (network error).");
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!goal) return;
    saving = true;
    try {
      await httpDeleteGoal(goal.id);
      ondeleted(goal.id);
      open = false;
    } catch (err) {
      error = errorMessage(err, "It couldn't be deleted (network error).");
    } finally {
      saving = false;
    }
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="max-h-[90dvh] max-w-md overflow-y-auto">
    <Dialog.Header>
      <Dialog.Title>{goal ? `Edit ${goal.name}` : "New goal"}</Dialog.Title>
    </Dialog.Header>
    <form class="space-y-4" onsubmit={save}>
      <div role="radiogroup" aria-label="Kind" class="grid grid-cols-2 rounded-md border border-line bg-panel-2 p-1">
        {#each [{ v: "goal", l: "Savings goal" }, { v: "buffer", l: "Buffer fund" }] as option (option.v)}
          <button
            type="button"
            role="radio"
            aria-checked={kind === option.v}
            onclick={() => (kind = option.v as GoalKind)}
            class="h-9 rounded text-sm font-semibold {kind === option.v ? 'bg-panel text-ink shadow-sm' : 'text-subtle hover:text-ink'}"
          >{option.l}</button>
        {/each}
      </div>
      <p class="-mt-2 text-[13px] text-subtle">
        {kind === "goal"
          ? "Saving for something by a date: the monthly amount is worked out for you."
          : "A fund for costs that come back (repairs, the dentist): a fixed amount each month until it's full."}
      </p>

      <label class="block space-y-1.5 text-sm font-medium">
        Name
        <Input bind:value={name} placeholder={kind === "goal" ? "MacBook Pro" : "Small repairs"} required />
      </label>
      <div class="grid grid-cols-2 gap-3">
        <label class="block space-y-1.5 text-sm font-medium">
          Target
          <Input bind:value={target} type="number" min="0.01" step="0.01" placeholder="2400" required />
        </label>
        <label class="block space-y-1.5 text-sm font-medium">
          Saved so far
          <Input bind:value={saved} type="number" min="0" step="0.01" placeholder="0" />
        </label>
      </div>
      {#if kind === "goal"}
        <label class="block space-y-1.5 text-sm font-medium">
          By
          <Input bind:value={targetMonth} type="month" required />
        </label>
      {:else}
        <label class="block space-y-1.5 text-sm font-medium">
          Each month
          <Input bind:value={monthly} type="number" min="0.01" step="0.01" placeholder="50" required />
        </label>
      {/if}
      {#if preview !== null}
        <p class="text-sm">
          {preview > 0 ? `That's ${formatMoney(preview)} to put aside this month.` : kind === "goal" ? "Already reached." : "Already full."}
        </p>
      {/if}

      <label class="flex cursor-pointer items-start gap-2.5">
        <Checkbox bind:checked={countsInBudget} class="mt-0.5 size-5 shrink-0" />
        <span>
          <span class="block text-sm font-semibold">Count it in my budget</span>
          <span class="block text-[13px] text-subtle">
            Takes the monthly amount out of what's left to invest, until it's {kind === "goal" ? "reached" : "full"}. Turn off for money that comes from elsewhere, like a bonus.
          </span>
        </span>
      </label>

      {#if error}<p class="text-sm font-semibold text-signal-text" role="alert">{error}</p>{/if}

      <Dialog.Footer class="items-center sm:justify-between">
        {#if goal}
          {#if confirmingDelete}
            <span class="flex items-center gap-2 text-sm">
              Delete it?
              <Button type="button" variant="destructive" size="sm" onclick={remove} disabled={saving}>Delete</Button>
              <Button type="button" variant="ghost" size="sm" onclick={() => (confirmingDelete = false)}>Keep</Button>
            </span>
          {:else}
            <button type="button" onclick={() => (confirmingDelete = true)} class="min-h-11 text-sm font-semibold text-signal-text">Delete</button>
          {/if}
        {:else}
          <span></span>
        {/if}
        <span class="flex gap-2 max-sm:w-full max-sm:flex-col-reverse">
          <Button type="button" variant="outline" onclick={() => (open = false)} class="max-sm:h-12">Cancel</Button>
          <Button type="submit" disabled={saving} class="max-sm:h-12">{saving ? "Saving…" : goal ? "Save" : "Add"}</Button>
        </span>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
