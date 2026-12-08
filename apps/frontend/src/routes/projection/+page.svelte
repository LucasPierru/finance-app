<svelte:options runes={true} />

<script lang="ts">
  import WealthSwitch from "#lib/components/shell/WealthSwitch.svelte";
  import { untrack } from "svelte";
  import { page } from "$app/state";
  import {
    investmentSettings,
    effectiveTotalRevenue,
    effectiveTotalCosts,
    calculateProjection,
  } from "#lib/stores/finance.js";
  import type { ProjectionPoint } from "#lib/stores/finance.js";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { Select, SelectContent, SelectItem, SelectTrigger } from "#lib/components/ui/select/index.ts";
  import { formatMoney } from "#lib/utils/money.ts";
  import ProjectionChart, { type Series } from "#lib/components/projection/ProjectionChart.svelte";
  import { planMonthlyExpenses, planMonthlyIncome } from "#lib/utils/budget.ts";
  import { goalsBudgetTotal } from "#lib/utils/goals.ts";
  import type { BudgetPlan } from "@finance-app/shared-types";
  import { AlertTriangle } from "lucide-svelte";

  const budgetPlans = $derived<BudgetPlan[]>(page.data.budgetPlans ?? []);

  let selectedPlanId = $state<string>(
    untrack(() => {
      const plans: BudgetPlan[] = page.data.budgetPlans ?? [];
      const fav = plans.find((p) => p.isFavorite);
      return (fav ?? plans[0])?.id ?? "";
    }),
  );

  // Scenarios, FIRE target and inflation are saved with the other projection settings.
  const bearReturn = $derived($investmentSettings.pessimisticReturn);
  const bullReturn = $derived($investmentSettings.optimisticReturn);
  const bearEnabled = $derived($investmentSettings.showPessimistic);
  const bullEnabled = $derived($investmentSettings.showOptimistic);
  const targetAmount = $derived($investmentSettings.fiTarget);
  const showRealValues = $derived($investmentSettings.showRealValues);
  const inflationRate = $derived($investmentSettings.inflationRate);

  function toggle(key: "showPessimistic" | "showOptimistic" | "showRealValues") {
    investmentSettings.update((settings) => ({ ...settings, [key]: !settings[key] }));
  }

  const selectedPlan = $derived(budgetPlans.find((p) => p.id === selectedPlanId) ?? null);

  const budgetMonthlyIncome = $derived(selectedPlan ? planMonthlyIncome(selectedPlan) : 0);
  // Money set aside for buffers and goals this month will be spent, so it isn't invested.
  const goalsThisMonth = $derived(goalsBudgetTotal(page.data.goals ?? []));
  const budgetMonthlyExpenses = $derived(selectedPlan ? planMonthlyExpenses(selectedPlan) + goalsThisMonth : 0);

  const activeRevenue = $derived(selectedPlan ? budgetMonthlyIncome : $effectiveTotalRevenue);
  const activeCosts = $derived(selectedPlan ? budgetMonthlyExpenses : $effectiveTotalCosts);
  const activeSurplus = $derived(activeRevenue - activeCosts);

  const baseProjection = $derived(calculateProjection(activeRevenue, activeCosts, $investmentSettings));

  const bearProjection = $derived(
    bearEnabled
      ? calculateProjection(activeRevenue, activeCosts, { ...$investmentSettings, annualReturn: bearReturn })
      : null,
  );

  const bullProjection = $derived(
    bullEnabled
      ? calculateProjection(activeRevenue, activeCosts, { ...$investmentSettings, annualReturn: bullReturn })
      : null,
  );

  function realValue(balance: number, year: number): number {
    if (!showRealValues || year === 0) return balance;
    return balance / Math.pow(1 + inflationRate / 100, year);
  }

  const fireYear = $derived.by(() => {
    if (!targetAmount || targetAmount <= 0) return null;
    for (const point of baseProjection) {
      if (realValue(point.balance, point.year) >= targetAmount) return point.year;
    }
    return null;
  });

  const startYear = new Date().getFullYear();
  const adjust = (points: ProjectionPoint[]) => points.map((p) => Math.round(realValue(p.balance, p.year)));

  const series = $derived.by<Series[]>(() => {
    const out: Series[] = [];
    if (bullEnabled && bullProjection) out.push({ id: "bull", label: `Optimistic ${bullReturn}%`, values: adjust(bullProjection) });
    out.push({ id: "base", label: `Base ${$investmentSettings.annualReturn}%`, values: adjust(baseProjection), main: true });
    if (bearEnabled && bearProjection) out.push({ id: "bear", label: `Pessimistic ${bearReturn}%`, values: adjust(bearProjection), dashed: true });
    return out;
  });

  function yearReached(points: ProjectionPoint[] | null): number | null {
    if (!points || targetAmount <= 0) return null;
    return points.find((p) => realValue(p.balance, p.year) >= targetAmount)?.year ?? null;
  }
  const bullYear = $derived(yearReached(bullProjection));
  const bearYear = $derived(yearReached(bearProjection));

  const endValue = $derived(Math.round(realValue(baseProjection[baseProjection.length - 1]?.balance ?? 0, $investmentSettings.years)));
  /** $1.33 million, $482,000: a projection isn't precise to the dollar. */
  const roughly = (value: number) =>
    value >= 1_000_000 ? `$${(value / 1_000_000).toFixed(2)} million` : formatMoney(Math.round(value / 1000) * 1000);
  const headline = $derived.by(() => {
    if (activeSurplus <= 0 && $investmentSettings.initialAmount <= 0) return "Nothing left to invest yet";
    if (targetAmount > 0) {
      return fireYear !== null
        ? `Your ${formatMoney(targetAmount)} target around ${startYear + fireYear}`
        : `Your ${formatMoney(targetAmount)} target is past ${startYear + $investmentSettings.years}`;
    }
    return `About ${roughly(endValue)} by ${startYear + $investmentSettings.years}`;
  });
  const explanation = $derived(
    `Base scenario at ${$investmentSettings.annualReturn}%` +
      (showRealValues ? `, in today's dollars (${inflationRate}% inflation)` : "") +
      `. Starts from ${formatMoney($investmentSettings.initialAmount)} and adds ${formatMoney(Math.max(activeSurplus, 0))} a month` +
      (selectedPlan ? ` from ${selectedPlan.name}` : " from your income and expenses") +
      ($investmentSettings.incomeGrowth ? `, with income growing ${$investmentSettings.incomeGrowth}% a year.` : "."),
  );

  const scenarioYear = (y: number | null, enabled: boolean) =>
    !enabled ? "Off" : targetAmount <= 0 ? "" : y === null ? `After ${startYear + $investmentSettings.years}` : `${startYear + y}`;

  // Every 5 years, and the last one.
  const tableRows = $derived(
    baseProjection.filter((p) => p.year > 0 && (p.year % 5 === 0 || p.year === $investmentSettings.years)),
  );
</script>

{#snippet field(id: string, label: string, hint: string = "")}
  <label for={id} class="text-sm font-medium">{label}{#if hint}<span class="block text-[13px] font-normal text-subtle">{hint}</span>{/if}</label>
{/snippet}

<div class="animate-fade-up space-y-5">
  <WealthSwitch current="projection" />
  <header>
    <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] md:text-[32px]">{headline}</h1>
    <p class="mt-1 max-w-3xl text-subtle">{explanation}</p>
  </header>

  {#if activeSurplus < 0}
    <div class="flex items-start gap-2.5 rounded-[10px] border border-signal-line bg-signal-soft px-4 py-3 text-sm text-signal-text" role="status">
      <AlertTriangle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>
        {selectedPlan ? `${selectedPlan.name} plans` : "Your expenses are"} <strong>{formatMoney(Math.abs(activeSurplus))} a month</strong> more than
        {selectedPlan ? "its income" : "your income"}, so nothing is added.
        {#if selectedPlan}<a href="/budget" class="font-semibold underline">Adjust the plan</a>{/if}
      </span>
    </div>
  {/if}

  <div class="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_320px]">
    <section class="min-w-0 rounded-[10px] border border-line bg-panel px-6 py-5" aria-label="Projection chart">
      <div class="mb-6 flex flex-wrap items-center justify-between gap-3">
        <div class="flex flex-wrap gap-2" role="group" aria-label="Scenarios">
          <span class="inline-flex h-10 items-center gap-2 rounded-full bg-ink px-3.5 text-sm font-semibold text-canvas">
            <span class="h-0.5 w-4 bg-data" aria-hidden="true"></span>Base {$investmentSettings.annualReturn}%
          </span>
          <button type="button" aria-pressed={bullEnabled} onclick={() => toggle("showOptimistic")}
            class="inline-flex h-10 items-center gap-2 rounded-full border px-3.5 text-sm font-semibold {bullEnabled ? 'border-control bg-panel-2' : 'border-line text-subtle'}">
            <span class="h-0.5 w-4 bg-subtle" aria-hidden="true"></span>Optimistic {bullReturn}%
          </button>
          <button type="button" aria-pressed={bearEnabled} onclick={() => toggle("showPessimistic")}
            class="inline-flex h-10 items-center gap-2 rounded-full border px-3.5 text-sm font-semibold {bearEnabled ? 'border-control bg-panel-2' : 'border-line text-subtle'}">
            <span class="w-4 border-t-2 border-dashed border-subtle" aria-hidden="true"></span>Pessimistic {bearReturn}%
          </button>
        </div>
        <div class="inline-flex rounded-md border border-line bg-panel-2 p-1" role="radiogroup" aria-label="Dollars">
          {#each [{ real: false, l: "Future dollars" }, { real: true, l: "Today's dollars" }] as opt (opt.l)}
            <button type="button" role="radio" aria-checked={showRealValues === opt.real}
              onclick={() => { if (showRealValues !== opt.real) toggle("showRealValues"); }}
              class="h-9 rounded px-3 text-sm font-semibold {showRealValues === opt.real ? 'bg-panel text-ink shadow-sm' : 'text-subtle hover:text-ink'}">{opt.l}</button>
          {/each}
        </div>
      </div>

      <ProjectionChart {series} {startYear} target={targetAmount} targetYear={fireYear} />

      <dl class="mt-2 grid gap-x-6 gap-y-1 border-t border-rule pt-3 text-sm sm:grid-cols-3">
        {#each [{ l: `Optimistic ${bullReturn}%`, v: scenarioYear(bullYear, bullEnabled) }, { l: `Base ${$investmentSettings.annualReturn}%`, v: scenarioYear(fireYear, true) }, { l: `Pessimistic ${bearReturn}%`, v: scenarioYear(bearYear, bearEnabled) }] as row (row.l)}
          {#if row.v}
            <div class="flex justify-between gap-3 sm:block">
              <dt class="text-subtle">{row.l}{targetAmount > 0 ? " reaches the target" : ""}</dt>
              <dd class="font-semibold">{row.v}</dd>
            </div>
          {/if}
        {/each}
      </dl>
    </section>

    <section class="rounded-[10px] border border-line bg-panel px-5 py-5" aria-labelledby="assumptions-title">
      <h2 id="assumptions-title" class="font-display text-lg font-semibold">Assumptions</h2>
      <div class="mt-4 space-y-4">
        <div class="space-y-1.5">
          <span class="text-sm font-medium" id="source-label">Monthly saving from</span>
          {#if budgetPlans.length > 0}
            <Select type="single" bind:value={selectedPlanId}>
              <SelectTrigger class="w-full" aria-labelledby="source-label">
                {selectedPlan ? `${selectedPlan.isFavorite ? "★ " : ""}${selectedPlan.name}` : "Income and expenses"}
              </SelectTrigger>
              <SelectContent>
                {#each budgetPlans as plan (plan.id)}
                  <SelectItem value={plan.id} label="{plan.isFavorite ? '★ ' : ''}{plan.name}" />
                {/each}
                <SelectItem value="" label="Income and expenses" />
              </SelectContent>
            </Select>
          {/if}
          <p class="tabular font-display text-2xl font-semibold">{formatMoney(activeSurplus)} <span class="font-sans text-sm font-normal text-subtle">a month</span></p>
          {#if selectedPlan}
            <p class="text-[13px] text-subtle">
              {formatMoney(budgetMonthlyIncome)} in, {formatMoney(budgetMonthlyExpenses)} planned out{goalsThisMonth > 0 ? `, including ${formatMoney(goalsThisMonth)} for goals this month` : ""}.
            </p>
          {/if}
        </div>

        <div class="grid grid-cols-2 gap-3 border-t border-rule pt-4">
          <div class="col-span-2 space-y-1.5">
            {@render field("starting-amount", "Starting amount")}
            <Input id="starting-amount" type="number" bind:value={$investmentSettings.initialAmount} min="0" step="100" />
          </div>
          <div class="space-y-1.5">
            {@render field("annual-return", "Return, %")}
            <Input id="annual-return" type="number" bind:value={$investmentSettings.annualReturn} min="0" max="50" step="0.5" />
          </div>
          <div class="space-y-1.5">
            {@render field("time-horizon", "Years")}
            <Input id="time-horizon" type="number" bind:value={$investmentSettings.years} min="1" max="50" />
          </div>
          <div class="space-y-1.5">
            {@render field("bull-return", "Optimistic, %")}
            <Input id="bull-return" type="number" bind:value={$investmentSettings.optimisticReturn} min="0" max="50" step="0.5" disabled={!bullEnabled} />
          </div>
          <div class="space-y-1.5">
            {@render field("bear-return", "Pessimistic, %")}
            <Input id="bear-return" type="number" bind:value={$investmentSettings.pessimisticReturn} min="0" max="50" step="0.5" disabled={!bearEnabled} />
          </div>
          <div class="space-y-1.5">
            {@render field("income-growth", "Income growth, %")}
            <Input id="income-growth" type="number" bind:value={$investmentSettings.incomeGrowth} min="-10" max="20" step="0.1" />
          </div>
          <div class="space-y-1.5">
            {@render field("expense-growth", "Spending growth, %")}
            <Input id="expense-growth" type="number" bind:value={$investmentSettings.expenseGrowth} min="-10" max="20" step="0.1" />
          </div>
          <div class="space-y-1.5">
            {@render field("dividend-yield", "Dividends, %")}
            <Input id="dividend-yield" type="number" bind:value={$investmentSettings.dividendYield} min="0" max="20" step="0.1" />
          </div>
          {#if showRealValues}
            <div class="space-y-1.5">
              {@render field("inflation", "Inflation, %")}
              <Input id="inflation" type="number" bind:value={$investmentSettings.inflationRate} min="0" max="20" step="0.1" />
            </div>
          {/if}
        </div>

        <div class="space-y-1.5 border-t border-rule pt-4">
          {@render field("fire-target", "Target", "The amount that would cover your spending. Leave 0 for none.")}
          <Input id="fire-target" type="number" bind:value={$investmentSettings.fiTarget} min="0" step="10000" placeholder="e.g. 1000000" />
        </div>
      </div>
    </section>
  </div>

  <section class="overflow-x-auto rounded-[10px] border border-line bg-panel" aria-labelledby="table-title">
    <h2 id="table-title" class="sr-only">Value by year</h2>
    <table class="w-full min-w-[520px] text-sm">
      <thead>
        <tr class="text-left text-[13px] text-subtle">
          <th class="px-5 pt-4 pb-2 font-medium">Year</th>
          {#if bearEnabled}<th class="px-5 pt-4 pb-2 text-right font-medium">Pessimistic</th>{/if}
          <th class="px-5 pt-4 pb-2 text-right font-medium">Base</th>
          {#if bullEnabled}<th class="px-5 pt-4 pb-2 text-right font-medium">Optimistic</th>{/if}
          <th class="px-5 pt-4 pb-2 text-right font-medium">You put in</th>
        </tr>
      </thead>
      <tbody>
        {#each tableRows as row (row.year)}
          {@const reached = targetAmount > 0 && fireYear !== null && row.year >= fireYear && row.year - 5 < fireYear}
          <tr class="border-t border-rule {reached ? 'bg-panel-2' : ''}">
            <td class="px-5 py-3"><span class="font-medium">{startYear + row.year}</span> <span class="text-subtle">· year {row.year}</span></td>
            {#if bearEnabled && bearProjection}<td class="tabular px-5 py-3 text-right">{formatMoney(realValue(bearProjection[row.year]?.balance ?? 0, row.year), { bare: true })}</td>{/if}
            <td class="tabular px-5 py-3 text-right font-semibold">{formatMoney(realValue(row.balance, row.year), { bare: true })}</td>
            {#if bullEnabled && bullProjection}<td class="tabular px-5 py-3 text-right">{formatMoney(realValue(bullProjection[row.year]?.balance ?? 0, row.year), { bare: true })}</td>{/if}
            <td class="tabular px-5 py-3 text-right text-subtle">{formatMoney(Math.max(0, realValue(row.totalInvested, row.year)), { bare: true })}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
</div>
