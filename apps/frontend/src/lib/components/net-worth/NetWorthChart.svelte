<svelte:options runes={true} />

<script lang="ts">
  /**
   * Net worth day by day: one line with a soft area on a scale fitted to the values (not from 0),
   * the latest value labelled above the line's end. `compact` (phones) drops the axis and keeps
   * two labels: where it started, and "Now".
   */
  import type { NetWorthPoint } from "@finance-app/shared-types";
  import { formatMoney } from "#lib/utils/money.ts";

  let { points, compact = false }: { points: NetWorthPoint[]; compact?: boolean } = $props();

  function niceStep(span: number): number {
    for (let exp = 0; exp <= 8; exp++) {
      for (const base of [1, 2, 2.5, 5]) {
        const step = base * 10 ** exp;
        if (span / step <= 4) return step;
      }
    }
    return 10 ** 9;
  }

  const values = $derived(points.map((p) => p.total));
  const scale = $derived.by(() => {
    const lo = Math.min(...values);
    const hi = Math.max(...values);
    const span = Math.max(hi - lo, Math.abs(hi) * 0.05, 100);
    const step = niceStep(span);
    const min = Math.floor((lo - span * 0.08) / step) * step;
    const max = Math.ceil((hi + span * 0.12) / step) * step;
    return { min, max, step };
  });
  const ticks = $derived.by(() => {
    const out: number[] = [];
    for (let v = scale.min; v <= scale.max + 1e-6; v += scale.step) out.push(v);
    return out;
  });

  const last = $derived(points.length - 1);
  const x = (i: number) => (last === 0 ? 0 : (i / last) * 600);
  const y = (v: number) => 200 - ((v - scale.min) / (scale.max - scale.min)) * 200;
  const line = $derived(values.map((v, i) => `${i === 0 ? "M" : "L"}${x(i).toFixed(2)} ${y(v).toFixed(2)}`).join(" "));
  const area = $derived(`${line} L600 200 L0 200 Z`);

  const short = (v: number) => {
    const a = Math.abs(v);
    const s = a >= 1_000_000 ? `$${+(a / 1_000_000).toFixed(2)}M` : a >= 1000 ? `$${+(a / 1000).toFixed(1)}k` : `$${a}`;
    return v < 0 ? `−${s}` : s;
  };
  const date = (iso: string) => new Date(`${iso}T12:00:00`);
  const fmt = (iso: string, opts: Intl.DateTimeFormatOptions) => date(iso).toLocaleDateString("en-CA", opts);

  // Five labels across: over a month or so they're days ("Nov 7"); longer, months, with the year
  // on the first and last ("Nov 2025 … Feb … Nov 2026").
  const byDay = $derived(points.length <= 62);
  const xLabels = $derived.by(() => {
    if (last < 1) return [];
    const idx = [...new Set([0, 1, 2, 3, 4].map((k) => Math.round((k / 4) * last)))];
    return idx.map((i, n) => {
      const iso = points[i].date;
      const edge = n === 0 || n === idx.length - 1;
      const text = byDay
        ? fmt(iso, { month: "short", day: "numeric" })
        : fmt(iso, edge ? { month: "short", year: "numeric" } : { month: "short" });
      return { i, text, pct: (i / last) * 100 };
    });
  });

  const end = $derived(values[last] ?? 0);
  const description = $derived(
    points.length > 0
      ? `Net worth from ${fmt(points[0].date, { month: "long", day: "numeric", year: "numeric" })} (${formatMoney(values[0])}) to today (${formatMoney(end)}).`
      : "",
  );
</script>

{#if compact}
  <figure class="relative mt-3.5 mb-5 h-[150px]">
    <svg width="100%" height="100%" viewBox="0 0 600 200" preserveAspectRatio="none" role="img" aria-label={description} class="absolute inset-0">
      <path d={area} class="fill-data-soft" />
      <path d={line} fill="none" class="stroke-data" stroke-width="3" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
    </svg>
    <span class="absolute left-0 -bottom-5 text-[13px] text-subtle">
      {fmt(points[0].date, byDay ? { month: "short", day: "numeric" } : { month: "short", year: "numeric" })} · {formatMoney(values[0])}
    </span>
    <span class="absolute right-0 -bottom-5 text-[13px] text-subtle">Now</span>
    <figcaption class="sr-only">{description}</figcaption>
  </figure>
{:else}
  <figure class="relative mt-3 mb-[26px] ml-12 h-[300px]">
    <svg width="100%" height="100%" viewBox="0 0 600 200" preserveAspectRatio="none" role="img" aria-label={description} class="absolute inset-0 overflow-visible">
      {#each ticks.slice(1) as tick (tick)}
        <path d="M0 {y(tick)}H600" class="stroke-track" vector-effect="non-scaling-stroke" />
      {/each}
      <path d={area} class="fill-data-soft" />
      <path d={line} fill="none" class="stroke-data" stroke-width="3" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
    </svg>

    {#each ticks as tick, n (tick)}
      <span class="tabular absolute -left-12 text-[13px] text-subtle" style={n === 0 ? "bottom: -10px" : `top: calc(${y(tick) / 2}% - 10px)`}>{short(tick)}</span>
    {/each}

    <span class="tabular absolute right-0 text-sm font-bold text-data" style="top: calc({y(end) / 2}% - 30px)">{formatMoney(end)}</span>

    <div aria-hidden="true">
      {#each xLabels as l, n (l.i)}
        <span
          class="absolute -bottom-[26px] text-[13px] whitespace-nowrap text-subtle {n === 0 ? '' : n === xLabels.length - 1 ? 'right-0' : '-translate-x-1/2'}"
          style={n === 0 ? "left: 0" : n === xLabels.length - 1 ? "" : `left: ${l.pct}%`}
        >{l.text}</span>
      {/each}
    </div>
    <figcaption class="sr-only">{description}</figcaption>
  </figure>
{/if}
