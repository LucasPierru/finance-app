<svelte:options runes={true} />

<script lang="ts">
  /** One budget line: spent of budget, a bar, and a tick for how much of the month has passed. */
  import { formatMoney } from "#lib/utils/money.ts";
  import type { BudgetLine } from "#lib/utils/overview.ts";

  let { line, progress }: { line: BudgetLine; progress: number } = $props();
</script>

<div>
  <div class="flex justify-between gap-2 text-sm">
    <span class="truncate font-medium">{line.name}</span>
    <span class="tabular whitespace-nowrap {line.over ? 'font-semibold text-signal-text' : 'text-subtle'}">
      {formatMoney(line.spent, { bare: true })} of {formatMoney(line.budget, { bare: true })}{#if line.over}
        · over {formatMoney(line.spent - line.budget, { bare: true })}{/if}
    </span>
  </div>
  <div
    class="relative mt-1.5 h-2 rounded bg-track"
    role="meter"
    aria-label={line.name}
    aria-valuemin={0}
    aria-valuemax={line.budget}
    aria-valuenow={line.spent}
    aria-valuetext="{formatMoney(line.spent)} of {formatMoney(line.budget)}"
  >
    <div class="h-full rounded {line.over ? 'bg-signal' : 'bg-data'}" style="width: {line.share * 100}%"></div>
    <div class="absolute -top-1 h-4 w-0.5 bg-ink" style="left: {progress * 100}%" aria-hidden="true"></div>
  </div>
</div>
