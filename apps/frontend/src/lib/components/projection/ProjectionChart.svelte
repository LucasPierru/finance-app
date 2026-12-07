<svelte:options runes={true} />

<script module lang="ts">
  export type Series = { id: string; label: string; values: number[]; main?: boolean; dashed?: boolean };
</script>

<script lang="ts">
  /**
   * Portfolio value over the years for each scenario: the base as a solid line with a soft area,
   * the others thinner, the FI target as a dotted line. Labels sit at the line ends, like the
   * Overview's chart, so there's no legend to decode.
   */
  import { formatMoney } from "#lib/utils/money.ts";

  let {
    series,
    startYear,
    target = 0,
    targetYear = null,
  }: {
    series: Series[];
    /** Calendar year of the first value. */
    startYear: number;
    target?: number;
    /** Years from now when the main series reaches the target, for the marker. */
    targetYear?: number | null;
  } = $props();

  const count = $derived(Math.max(...series.map((s) => s.values.length), 2));
  const years = $derived(count - 1);

  function niceStep(max: number): number {
    for (let exp = 3; exp <= 8; exp++) {
      for (const base of [1, 2, 2.5, 5]) {
        const step = base * 10 ** exp;
        if (max / step <= 4) return step;
      }
    }
    return 10 ** 9;
  }
  const top = $derived.by(() => {
    const max = Math.max(...series.flatMap((s) => s.values), target, 1000);
    const step = niceStep(max);
    return { max: Math.ceil((max * 1.05) / step) * step, step };
  });
  const ticks = $derived.by(() => {
    const out: number[] = [];
    for (let v = top.step; v < top.max; v += top.step) out.push(v);
    return out;
  });

  const x = (i: number) => (i / years) * 300;
  const y = (v: number) => 100 - (Math.max(v, 0) / top.max) * 100;
  const path = (values: number[]) => values.map((v, i) => `${i === 0 ? "M" : "L"}${x(i).toFixed(2)} ${y(v).toFixed(2)}`).join(" ");
  const short = (v: number) =>
    v >= 1_000_000 ? `$${+(v / 1_000_000).toFixed(2)}M` : v >= 1000 ? `$${Math.round(v / 1000)}k` : `$${Math.round(v)}`;

  const xLabels = $derived.by(() => {
    const step = years <= 10 ? 2 : years <= 30 ? 5 : 10;
    const out: number[] = [];
    for (let i = 0; i <= years; i += step) out.push(i);
    if (years - out[out.length - 1] >= step / 2) out.push(years);
    return out;
  });

  // End labels, nudged apart so they don't overlap.
  const ends = $derived.by(() => {
    const items = series
      .map((s) => ({ ...s, end: s.values[s.values.length - 1] ?? 0 }))
      .sort((a, b) => b.end - a.end)
      .map((s) => ({ ...s, top: y(s.end) }));
    for (let i = 1; i < items.length; i++) {
      if (items[i].top - items[i - 1].top < 9) items[i].top = items[i - 1].top + 9;
    }
    return items;
  });

  const description = $derived(
    series.map((s) => `${s.label}: ${formatMoney(s.values[s.values.length - 1] ?? 0)} in ${startYear + years}`).join("; ") +
      (target > 0 ? `. Target ${formatMoney(target)}.` : "."),
  );
</script>

<figure class="relative mr-0 mb-7 ml-12 h-[300px] md:mr-36 md:h-[340px]">
  <svg width="100%" height="100%" viewBox="0 0 300 100" preserveAspectRatio="none" role="img" aria-label={description} class="absolute inset-0 overflow-visible">
    {#each ticks as tick (tick)}
      <path d="M0 {y(tick)}H300" class="stroke-track" stroke-width="1" vector-effect="non-scaling-stroke" />
    {/each}
    <path d="M0 100H300" class="stroke-line" stroke-width="1" vector-effect="non-scaling-stroke" />
    {#each series as s (s.id)}
      {#if s.main}
        <path d="{path(s.values)} L300 100 L0 100 Z" class="fill-data-soft" />
      {/if}
    {/each}
    {#if target > 0}
      <path d="M0 {y(target)}H300" class="stroke-ink" stroke-width="1" stroke-dasharray="2 4" vector-effect="non-scaling-stroke" />
    {/if}
    {#each series as s (s.id)}
      <path
        d={path(s.values)}
        fill="none"
        class={s.main ? "stroke-data" : "stroke-subtle"}
        stroke-width={s.main ? 3 : 1.5}
        stroke-dasharray={s.dashed ? "5 5" : undefined}
        stroke-linejoin="round"
        vector-effect="non-scaling-stroke"
      />
    {/each}
    {#if targetYear !== null && targetYear <= years && target > 0}
      <path d="M{x(targetYear)} {y(target)}V100" class="stroke-ink" stroke-width="1" vector-effect="non-scaling-stroke" />
    {/if}
  </svg>

  {#each ticks as tick (tick)}
    <span class="absolute -left-12 text-[13px] text-subtle" style="top: calc({y(tick)}% - 10px)">{short(tick)}</span>
  {/each}
  <span class="absolute -bottom-2.5 -left-12 text-[13px] text-subtle">$0</span>

  {#if target > 0}
    <span class="absolute left-1 bg-panel px-1 text-[13px] font-medium" style="top: calc({y(target)}% - 22px)">
      Target {formatMoney(target)}{#if targetYear !== null && targetYear <= years}{` · reached ${startYear + targetYear}`}{/if}
    </span>
  {/if}

  {#each ends as s (s.id)}
    <span
      class="absolute left-[calc(100%+8px)] hidden text-[13px] whitespace-nowrap md:block {s.main ? 'font-semibold text-data' : 'text-subtle'}"
      style="top: calc({s.top}% - 9px)"
    >
      {s.label} {short(s.end)}
    </span>
  {/each}

  <div aria-hidden="true" class="absolute inset-x-0 -bottom-6 text-[13px] text-subtle">
    {#each xLabels as i (i)}
      <span class="absolute {i === 0 ? '' : i === years ? '-translate-x-full' : '-translate-x-1/2'}" style="left: {(i / years) * 100}%">{startYear + i}</span>
    {/each}
  </div>
  <figcaption class="sr-only">{description}</figcaption>
</figure>
