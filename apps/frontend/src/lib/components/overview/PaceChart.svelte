<svelte:options runes={true} />

<script lang="ts">
  /**
   * Cumulative spending through the month: this month as a solid line with a soft area,
   * the previous month dashed, the plan as a dotted ceiling, and a "Today" marker. Labels sit on
   * the line ends instead of a legend.
   */
  import { formatMoney } from "#lib/utils/money.ts";

  let {
    current,
    previous,
    elapsed,
    today,
    plan = null,
    monthLabel,
    monthShort,
    previousLabel,
    isCurrentMonth,
  }: {
    /** Running total for each day of this month. */
    current: number[];
    /** Running total for each day of the previous month (empty when there's none). */
    previous: number[];
    /** Days to draw for this month. */
    elapsed: number;
    /** Today's day of the month, for the marker (current month only). */
    today: number;
    /** The plan's monthly spending budget. */
    plan?: number | null;
    /** "November" */
    monthLabel: string;
    /** "Nov", for the day labels under the chart. */
    monthShort: string;
    previousLabel: string;
    isCurrentMonth: boolean;
  } = $props();

  const days = $derived(current.length);
  const shown = $derived(current.slice(0, Math.max(elapsed, 1)));

  function niceStep(max: number): number {
    for (const step of [25, 50, 100, 250, 500, 1000, 2000, 2500, 5000, 10000, 20000, 50000]) {
      if (max / step <= 4) return step;
    }
    return 100000;
  }

  const top = $derived.by(() => {
    const max = Math.max(...shown, ...previous, plan ?? 0, 1);
    const step = niceStep(max);
    return { max: Math.ceil((max * 1.08) / step) * step, step };
  });
  const ticks = $derived.by(() => {
    const out: number[] = [];
    for (let v = top.step; v < top.max; v += top.step) out.push(v);
    return out;
  });

  // The SVG is 300 × 100 units, stretched to the box; x is the day (1 at the left edge).
  const x = (day: number) => (days <= 1 ? 0 : ((day - 1) / (days - 1)) * 300);
  const y = (value: number) => 100 - (value / top.max) * 100;
  const path = (values: number[]) => values.map((v, i) => `${i === 0 ? "M" : "L"}${x(i + 1).toFixed(1)} ${y(v).toFixed(1)}`).join(" ");

  const currentPath = $derived(path(shown));
  const areaPath = $derived(`${currentPath} L${x(shown.length).toFixed(1)} 100 L0 100 Z`);
  const previousPath = $derived(previous.length > 0 ? path(previous.slice(0, days)) : "");
  const lastValue = $derived(shown[shown.length - 1] ?? 0);
  const lastX = $derived((x(shown.length) / 300) * 100);
  const lastY = $derived(y(lastValue));
  const previousEnd = $derived(previous.length > 0 ? previous[Math.min(previous.length, days) - 1] : null);
  const middle = $derived(Math.ceil(days / 2));
  const middlePct = $derived((x(middle) / 300) * 100);
  // "Today" replaces the day labels it would overlap.
  const todayX = $derived((x(today) / 300) * 100);
  const showToday = $derived(isCurrentMonth && today > 1 && today < days);
  const clear = (pct: number) => !showToday || Math.abs(pct - todayX) > 22;

  const description = $derived(
    `Cumulative spending: ${monthLabel} reaches ${formatMoney(lastValue)} by day ${shown.length}` +
      (previousEnd !== null ? `; ${previousLabel} ended at ${formatMoney(previousEnd)}` : "") +
      (plan ? `; the plan is ${formatMoney(plan)} for the month.` : "."),
  );
</script>

<figure class="relative mb-6 ml-11 h-[260px] md:h-[300px]">
  <svg
    width="100%"
    height="100%"
    viewBox="0 0 300 100"
    preserveAspectRatio="none"
    role="img"
    aria-label={description}
    class="absolute inset-0 overflow-visible"
  >
    {#each ticks as tick (tick)}
      <path d="M0 {y(tick)}H300" class="stroke-track" stroke-width="1" vector-effect="non-scaling-stroke" />
    {/each}
    {#if plan}
      <path
        d="M0 {y(plan)}H300"
        class="stroke-ink"
        stroke-width="1"
        stroke-dasharray="2 4"
        vector-effect="non-scaling-stroke"
      />
    {/if}
    <path d={areaPath} class="fill-data-soft" />
    {#if previousPath}
      <path
        d={previousPath}
        fill="none"
        class="stroke-subtle"
        stroke-width="1.5"
        stroke-dasharray="5 5"
        vector-effect="non-scaling-stroke"
      />
    {/if}
    <path
      d={currentPath}
      fill="none"
      class="stroke-data"
      stroke-width="3"
      stroke-linejoin="round"
      vector-effect="non-scaling-stroke"
    />
    {#if isCurrentMonth}
      <path d="M{x(today)} 0V100" class="stroke-ink" stroke-width="1" vector-effect="non-scaling-stroke" />
    {/if}
  </svg>

  <!-- Axis and line-end labels, in HTML so they don't stretch. -->
  {#each ticks as tick (tick)}
    <span class="absolute -left-11 text-[13px] text-subtle" style="top: calc({y(tick)}% - 10px)">
      {tick >= 1000 ? `$${tick / 1000}k` : `$${tick}`}
    </span>
  {/each}
  <span class="absolute -left-11 -bottom-2.5 text-[13px] text-subtle">$0</span>
  {#if plan}
    <span class="absolute right-0 text-[13px] font-medium" style="top: calc({y(plan)}% - 24px)">
      Plan: {formatMoney(plan)} for the month
    </span>
  {/if}
  <span
    class="absolute bg-panel px-1 text-sm font-semibold whitespace-nowrap text-data"
    style={lastX > 70
      ? `right: calc(${100 - lastX}% + 8px); top: calc(${lastY}% + 4px)`
      : `left: calc(${lastX}% + 8px); top: calc(${lastY}% + 2px)`}
  >
    {monthLabel}
    {formatMoney(lastValue)}
  </span>
  {#if previousEnd !== null}
    <span
      class="absolute right-0 bg-panel px-1 text-[13px] whitespace-nowrap text-subtle"
      style="top: calc({y(previousEnd)}% + 6px)"
    >
      {previousLabel}
      {formatMoney(previousEnd)}
    </span>
  {/if}

  <div aria-hidden="true" class="absolute inset-x-0 -bottom-6 text-[13px] text-subtle">
    {#if clear(0)}<span class="absolute left-0">{monthShort} 1</span>{/if}
    {#if clear(middlePct)}
      <span class="absolute -translate-x-1/2" style="left: {middlePct}%">{monthShort} {middle}</span>
    {/if}
    {#if clear(100)}<span class="absolute right-0">{monthShort} {days}</span>{/if}
    {#if showToday}
      <span class="absolute -translate-x-1/2 font-semibold text-ink" style="left: {todayX}%">Today</span>
    {/if}
  </div>
  <figcaption class="sr-only">{description}</figcaption>
</figure>
