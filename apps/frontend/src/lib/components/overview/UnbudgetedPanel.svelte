<svelte:options runes={true} />

<script lang="ts">
  /**
   * The month's spending that no line of the plan covers: how much, what share of the month, and
   * which categories, each linking to its transactions so a misfiled one can be recategorized.
   * Spending without a category is the only part marked as needing attention (signal).
   */
  import { formatMoney } from "#lib/utils/money.ts";
  import type { UnbudgetedCategory } from "#lib/utils/overview.ts";

  const SHOWN = 5;

  let {
    total,
    monthSpending,
    monthLabel,
    rows,
    editHref,
  }: {
    /** Spending outside every line. */
    total: number;
    /** All of the month's spending. */
    monthSpending: number;
    /** "December". */
    monthLabel: string;
    rows: UnbudgetedCategory[];
    /** The plan's edit page, to add or change lines. */
    editHref: string;
  } = $props();

  let expanded = $state(false);
  const share = $derived(monthSpending > 0 ? Math.min(total / monthSpending, 1) : 0);
  const largest = $derived(rows[0]?.amount ?? 0);
  const visible = $derived(expanded ? rows : rows.slice(0, SHOWN));
  const uncategorized = $derived(rows.filter((r) => !r.categorized).reduce((sum, r) => sum + r.amount, 0));
</script>

<section class="mt-5 rounded-md border border-line bg-panel-2 p-4 md:p-5" aria-labelledby="unbudgeted-title">
  <div class="flex flex-wrap items-start justify-between gap-x-6 gap-y-2">
    <div class="min-w-0 flex-[1_1_260px]">
      <h3 id="unbudgeted-title" class="font-display text-lg font-semibold">Outside your plan</h3>
      <p class="mt-0.5 text-sm text-subtle">
        {Math.round(share * 100)}% of {monthLabel}'s spending isn't covered by any line.
        {#if uncategorized > 0.5}
          <span class="font-medium text-signal-text">{formatMoney(uncategorized, { bare: true })} has no category.</span>
        {/if}
      </p>
    </div>
    <p class="tabular font-display text-2xl font-semibold whitespace-nowrap">
      {formatMoney(total, { bare: true, cents: true })}
    </p>
  </div>

  <div
    class="mt-3 h-1.5 rounded bg-track"
    role="meter"
    aria-label="Share of the month's spending outside the plan"
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round(share * 100)}
    aria-valuetext="{Math.round(share * 100)}% of the month's spending"
  >
    <div class="h-full rounded bg-ink" style="width: {share * 100}%"></div>
  </div>

  {#if rows.length > 0}
    <ul class="mt-4 divide-y divide-rule">
      {#each visible as row (row.name)}
        <li>
          <a
            href={row.href}
            class="group grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-1 py-2.5 sm:grid-cols-[minmax(0,12rem)_minmax(0,1fr)_auto]"
            title="See these transactions to check or change their category"
          >
            <span class="flex min-w-0 items-center gap-2 font-medium">
              {#if !row.categorized}
                <span class="h-2 w-2 shrink-0 rounded-full bg-signal" aria-hidden="true"></span>
              {/if}
              <span class="truncate group-hover:text-data">{row.name}</span>
              {#if !row.categorized}
                <span class="shrink-0 text-xs font-semibold text-signal-text">No category</span>
              {/if}
            </span>
            <span class="col-span-2 row-start-2 h-1.5 rounded bg-track sm:col-span-1 sm:row-start-auto" aria-hidden="true">
              <span
                class="block h-full rounded {row.categorized ? 'bg-data' : 'bg-signal'}"
                style="width: {largest > 0 ? (row.amount / largest) * 100 : 0}%"
              ></span>
            </span>
            <span class="flex items-center gap-3 justify-self-end">
              <span class="tabular font-semibold">{formatMoney(row.amount, { bare: true, cents: true })}</span>
              <span class="hidden text-sm font-semibold text-data group-hover:inline sm:inline sm:opacity-0 sm:group-hover:opacity-100 sm:group-focus-visible:opacity-100">
                Review →
              </span>
            </span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="mt-3 flex flex-wrap items-center justify-between gap-3">
    {#if rows.length > SHOWN}
      <button type="button" class="text-sm font-semibold text-subtle hover:text-ink" onclick={() => (expanded = !expanded)}>
        {expanded ? "Show fewer" : `Show ${rows.length - SHOWN} more`}
      </button>
    {:else}
      <span></span>
    {/if}
    <a href={editHref} class="inline-flex h-11 items-center rounded-md border border-control px-3.5 text-sm font-semibold hover:bg-panel">
      Edit budget
    </a>
  </div>
</section>
