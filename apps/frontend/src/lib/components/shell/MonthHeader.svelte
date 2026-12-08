<svelte:options runes={true} />

<script lang="ts">
  /**
   * A page's heading with the month it shows: ‹ December 2026 › with a line under it and the
   * page's actions on the right. Without `onchange` or a bound value it reads and writes `?month=`.
   */
  import type { Snippet } from "svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";

  let {
    value = $bindable<string>(),
    onchange,
    title,
    subtitle,
    actions,
  }: {
    value?: string;
    onchange?: (month: string) => void;
    /** Shown above the month, e.g. "Transactions"; without it the month is the heading. */
    title?: string;
    subtitle?: string;
    actions?: Snippet;
  } = $props();

  const today = new Date();
  const thisMonth = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}`;

  const effectiveValue = $derived.by(() => {
    if (value !== undefined && /^\d{4}-\d{2}$/.test(value)) return value;
    return page.url.searchParams.get("month") || thisMonth;
  });
  const [year, month] = $derived(effectiveValue.split("-").map(Number));
  const label = $derived(new Date(year, month - 1, 1).toLocaleDateString("en-CA", { month: "long", year: "numeric" }));

  const key = (y: number, m: number) => {
    const d = new Date(y, m - 1, 1);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
  };
  const atLatest = $derived(effectiveValue >= thisMonth);
  const atEarliest = $derived(effectiveValue <= key(today.getFullYear() - 2, 1));

  function navigate(next: string) {
    if (onchange) onchange(next);
    else if (value !== undefined) value = next;
    else {
      const params = new URLSearchParams(page.url.search);
      params.set("month", next);
      params.delete("page");
      goto(`?${params}`);
    }
  }

  const stepClass =
    "grid h-11 w-11 shrink-0 place-items-center rounded-md text-ink hover:bg-panel-2 disabled:cursor-not-allowed disabled:opacity-45 md:border md:border-control md:bg-panel md:disabled:hover:bg-panel";
</script>

<header class="flex flex-wrap items-center justify-between gap-4">
  <div class="flex min-w-0 items-center gap-2">
    <button type="button" class={stepClass} onclick={() => navigate(key(year, month - 1))} disabled={atEarliest} aria-label="Previous month">
      <span aria-hidden="true" class="-mt-1 font-sans text-[28px] leading-none">‹</span>
    </button>
    <div class="min-w-0">
      {#if title}
        <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] md:text-[32px]">{title}</h1>
        <p class="text-sm text-subtle"><span class="font-semibold text-ink">{label}</span>{#if subtitle}{` · ${subtitle}`}{/if}</p>
      {:else}
        <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] md:text-[32px]">{label}</h1>
        {#if subtitle}<p class="text-sm text-subtle">{subtitle}</p>{/if}
      {/if}
    </div>
    <button type="button" class={stepClass} onclick={() => navigate(key(year, month + 1))} disabled={atLatest} aria-label="Next month">
      <span aria-hidden="true" class="-mt-1 font-sans text-[28px] leading-none">›</span>
    </button>
  </div>
  {#if actions}
    <div class="flex w-full flex-wrap items-center justify-end gap-2.5 sm:w-auto">{@render actions()}</div>
  {/if}
</header>
