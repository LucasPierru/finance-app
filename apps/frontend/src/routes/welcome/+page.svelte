<svelte:options runes={true} />

<script lang="ts">
  /**
   * First-run setup (FIN-FR-65): where the numbers come from, the categories, a first plan and the
   * projection basics. Every step can be skipped; the Overview offers to resume until the user
   * finishes or dismisses it.
   */
  import { untrack } from "svelte";
  import { goto, refreshAll } from "$app/navigation";
  import { page } from "$app/state";
  import { Check } from "lucide-svelte";
  import type { BankConnectionState, BudgetPlan, FinanceCategory } from "@finance-app/shared-types";
  import Logo from "#lib/components/shell/Logo.svelte";
  import BankConnect from "#lib/components/BankConnect.svelte";
  import EntryFormCard from "#lib/components/EntryFormCard.svelte";
  import BudgetPlanForm from "#lib/components/BudgetPlanForm.svelte";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { authState, setOnboardingFinished } from "#lib/stores/auth.ts";
  import { bankError, bankState } from "#lib/stores/banking.ts";
  import { costs, investmentSettings, revenues } from "#lib/stores/finance.js";
  import { errorMessage, notify } from "#lib/stores/notifications.ts";
  import { httpPostCategory } from "#lib/requests/finance.ts";
  import { emptyBankState } from "#lib/utils/finance-view.ts";
  import { formatMoney } from "#lib/utils/money.ts";

  type StepId = "source" | "categories" | "plan" | "projection";
  const steps: Array<{ id: StepId; label: string }> = [
    { id: "source", label: "Where your numbers come from" },
    { id: "categories", label: "Check categories" },
    { id: "plan", label: "First budget plan" },
    { id: "projection", label: "Projection basics" },
  ];

  const stepId = $derived<StepId>((steps.find((s) => s.id === page.url.searchParams.get("step"))?.id ?? "source") as StepId);
  const index = $derived(steps.findIndex((s) => s.id === stepId));

  const bank = $derived<BankConnectionState>($bankState.connected ? $bankState : (page.data.initialBankState ?? emptyBankState));
  let categories = $state<FinanceCategory[]>(page.data.allCategories ?? []);
  let plans = $state<BudgetPlan[]>(page.data.budgetPlans ?? []);
  let visited = $state(new Set<StepId>());
  $effect(() => {
    const id = stepId;
    untrack(() => {
      if (!visited.has(id)) visited = new Set([...visited, id]);
    });
  });

  const done: Record<StepId, boolean> = $derived({
    source: bank.connected || $revenues.length > 0 || $costs.length > 0,
    categories: visited.has("categories") && index > 1,
    plan: plans.length > 0,
    projection: false,
  });

  const firstName = $derived(($authState.user?.name ?? "").split(" ")[0]);

  function go(id: StepId) {
    goto(`?step=${id}`, { reset: true });
  }
  const next = () => (index < steps.length - 1 ? go(steps[index + 1].id) : finish());
  const back = () => index > 0 && go(steps[index - 1].id);

  let finishing = $state(false);
  async function finish() {
    finishing = true;
    try {
      await setOnboardingFinished(true);
      await goto("/");
    } catch (error) {
      notify(`Your setup couldn't be saved (${errorMessage(error, "network error")}).`);
    } finally {
      finishing = false;
    }
  }

  // ── Categories ────────────────────────────────────────────────────────────
  let newCategory = $state("");
  let newCategoryType = $state<"expense" | "income">("expense");
  let addingCategory = $state(false);
  async function addCategory(event: SubmitEvent) {
    event.preventDefault();
    const name = newCategory.trim();
    if (!name) return;
    addingCategory = true;
    try {
      const created = await httpPostCategory({ name, type: newCategoryType });
      categories = [...categories, created];
      newCategory = "";
    } catch (error) {
      notify(`The category couldn't be added (${errorMessage(error, "network error")}).`);
    } finally {
      addingCategory = false;
    }
  }

  // ── Projection ────────────────────────────────────────────────────────────
  const investments = $derived(
    (bank.accounts ?? [])
      .filter((a) => a.type === "investment" && a.currentBalance !== null)
      .reduce((sum, a) => sum + (a.currentBalance ?? 0), 0),
  );
</script>

<svelte:head><title>Set up Runway</title></svelte:head>

<div class="grid min-h-full grid-rows-[auto_1fr] bg-canvas text-ink lg:grid-cols-[300px_minmax(0,1fr)] lg:grid-rows-1">
  <aside class="bg-nav px-6 py-6 text-nav-text lg:px-8 lg:py-10">
    <div class="flex items-center gap-2.5 font-display text-xl font-semibold"><Logo /> Runway</div>
    <h1 class="mt-8 font-display text-[28px] leading-tight font-semibold">Welcome{firstName ? `, ${firstName}` : ""}</h1>
    <p class="mt-1 text-nav-muted">Four short steps. Skip any and come back to it from the Overview.</p>
    <ol class="mt-6 hidden space-y-1 lg:block">
      <li class="flex items-center gap-3 rounded-md px-2 py-2 text-nav-muted">
        <span class="grid h-6 w-6 place-items-center rounded-full bg-nav-accent text-[#06222e]"><Check class="h-3.5 w-3.5" /></span>
        Your account
      </li>
      {#each steps as step, i (step.id)}
        <li>
          <a
            href="?step={step.id}"
            aria-current={step.id === stepId ? "step" : undefined}
            class="flex items-center gap-3 rounded-md px-2 py-2 {step.id === stepId ? 'bg-nav-rule font-semibold' : 'text-nav-muted hover:text-nav-text'}"
          >
            <span class="grid h-6 w-6 shrink-0 place-items-center rounded-full text-[13px] font-semibold {done[step.id] ? 'bg-nav-accent text-[#06222e]' : 'border border-nav-muted'}">
              {#if done[step.id]}<Check class="h-3.5 w-3.5" />{:else}{i + 1}{/if}
            </span>
            {step.label}
          </a>
        </li>
      {/each}
    </ol>
  </aside>

  <main class="px-5 py-8 md:px-10 lg:py-12">
    <div class="max-w-3xl">
      <p class="text-sm font-semibold text-subtle">Step {index + 1} of {steps.length}</p>

      {#if stepId === "source"}
        <h2 class="mt-1 font-display text-[28px] leading-tight font-semibold tracking-[-0.02em]">Where should your numbers come from?</h2>
        {#if $bankError}
          <p class="mt-4 rounded-md border border-signal-line bg-signal-soft px-3 py-2 text-sm font-medium text-signal-text" role="alert">{$bankError}</p>
        {/if}
        <div class="mt-6 grid gap-5 md:grid-cols-2">
          <section class="rounded-[10px] border-2 border-ink bg-panel p-5" aria-labelledby="bank-title">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <h3 id="bank-title" class="font-display text-lg font-semibold">Connect my bank</h3>
              <span class="rounded-full bg-ink px-2.5 py-0.5 text-[13px] font-semibold text-canvas">Recommended</span>
            </div>
            <ul class="mt-3 space-y-1.5 text-sm text-subtle">
              <li>Accounts, balances and transactions come in by themselves.</li>
              <li>Read-only: Runway can never move money.</li>
              <li>You sign in at your bank through Plaid; Runway never sees your password.</li>
            </ul>
            <div class="mt-5">
              {#if bank.connected}
                <p class="mb-3 flex items-center gap-2 text-sm font-semibold"><Check class="h-4 w-4 text-data" /> {bank.connections?.map((c) => c.institutionName ?? "Bank").join(", ") || "Bank"} connected</p>
              {/if}
              <BankConnect label={bank.connected ? "Connect another bank" : "Connect with Plaid"} onconnected={() => refreshAll()} />
            </div>
          </section>

          <section class="rounded-[10px] border border-line bg-panel p-5" aria-labelledby="manual-title">
            <h3 id="manual-title" class="font-display text-lg font-semibold">Enter it myself</h3>
            <p class="mt-3 text-sm text-subtle">
              Add your pay, rent and regular bills as recurring entries. A quick start; you can connect a bank later.
            </p>
            {#if $revenues.length + $costs.length > 0}
              <ul class="mt-4 divide-y divide-rule rounded-md border border-line text-sm">
                {#each [...$revenues.map((r) => ({ ...r, flow: 1 })), ...$costs.map((c) => ({ ...c, flow: -1 }))] as entry (entry.id)}
                  <li class="flex justify-between gap-3 px-3 py-2">
                    <span class="truncate">{entry.name} <span class="text-subtle">· {entry.frequency}</span></span>
                    <span class="tabular">{formatMoney(entry.flow * Number(entry.rawAmount), { sign: "always", cents: true, bare: true })}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        </div>
        <div class="mt-5 grid gap-5 md:grid-cols-2">
          <EntryFormCard variant="income" />
          <EntryFormCard variant="expense" />
        </div>
        <details class="mt-6 text-sm">
          <summary class="cursor-pointer font-semibold text-data">What Runway stores and why</summary>
          <ul class="mt-2 space-y-1 text-subtle">
            <li><strong class="text-ink">Stored:</strong> balances, transactions and the categories you choose. Bank access tokens are encrypted.</li>
            <li><strong class="text-ink">Never stored:</strong> bank passwords and card numbers.</li>
            <li><strong class="text-ink">Yours to take:</strong> you can disconnect a bank and delete what came from it in Settings at any time.</li>
          </ul>
        </details>
      {:else if stepId === "categories"}
        <h2 class="mt-1 font-display text-[28px] leading-tight font-semibold tracking-[-0.02em]">Do these categories fit how you spend?</h2>
        <p class="mt-2 text-subtle">
          Every transaction gets one. Runway guesses from the merchant; you can change any of them from Transactions.
          Add the ones you're missing; only you see them.
        </p>
        {#each [{ type: "expense", label: "Spending" }, { type: "income", label: "Income" }] as group (group.type)}
          <section class="mt-6" aria-label={group.label}>
            <h3 class="text-sm font-semibold text-subtle">{group.label}</h3>
            <ul class="mt-2 flex flex-wrap gap-2">
              {#each categories.filter((c) => c.type === group.type) as category (category.id)}
                <li class="rounded-full border border-line bg-panel px-3 py-1.5 text-sm" title={category.subCategories.map((s) => s.name).join(", ")}>
                  {category.name}{#if category.subCategories.length > 0}<span class="text-subtle">{` · ${category.subCategories.length}`}</span>{/if}
                </li>
              {/each}
            </ul>
          </section>
        {/each}
        <form class="mt-6 flex flex-wrap items-end gap-3" onsubmit={addCategory}>
          <label class="block w-full space-y-1.5 sm:w-64">
            <span class="text-sm font-medium">New category</span>
            <Input bind:value={newCategory} placeholder="e.g. Pets" />
          </label>
          <div class="inline-flex rounded-md border border-line bg-panel-2 p-1" role="radiogroup" aria-label="Kind">
            {#each [{ v: "expense", l: "Spending" }, { v: "income", l: "Income" }] as opt (opt.v)}
              <button type="button" role="radio" aria-checked={newCategoryType === opt.v} onclick={() => (newCategoryType = opt.v as "expense" | "income")}
                class="h-9 rounded px-3 text-sm font-semibold {newCategoryType === opt.v ? 'bg-panel text-ink shadow-sm' : 'text-subtle hover:text-ink'}">{opt.l}</button>
            {/each}
          </div>
          <Button type="submit" variant="outline" disabled={!newCategory.trim() || addingCategory}>{addingCategory ? "Adding…" : "Add"}</Button>
        </form>
      {:else if stepId === "plan"}
        <h2 class="mt-1 font-display text-[28px] leading-tight font-semibold tracking-[-0.02em]">Make a first budget plan</h2>
        <p class="mt-2 text-subtle">
          A monthly amount for each kind of spending, and your income. What's left is what the projection invests. Rough
          numbers are fine; the Budget page shows how each month compares.
        </p>
        {#if plans.length > 0}
          <p class="mt-5 flex items-center gap-2 rounded-md border border-line bg-panel px-4 py-3 text-sm">
            <Check class="h-4 w-4 text-data" /> You have {plans.map((p) => p.name).join(", ")}. Change it any time from Budget.
          </p>
        {:else}
          <div class="mt-6 rounded-[10px] border border-line bg-panel p-5">
            <BudgetPlanForm categories={categories} oncreated={(plan) => { plans = [...plans, plan]; next(); }} oncancel={next} />
          </div>
        {/if}
      {:else}
        <h2 class="mt-1 font-display text-[28px] leading-tight font-semibold tracking-[-0.02em]">Projection basics</h2>
        <p class="mt-2 text-subtle">
          The projection invests what your plan leaves each month. Tell it where you start and what return to expect; you
          can change everything on the Projection page.
        </p>
        <div class="mt-6 grid max-w-xl gap-4 sm:grid-cols-3">
          <label class="block space-y-1.5 sm:col-span-3">
            <span class="text-sm font-medium">Already invested</span>
            <Input type="number" min="0" step="100" bind:value={$investmentSettings.initialAmount} />
            {#if investments > 0 && $investmentSettings.initialAmount !== Math.round(investments)}
              <button type="button" class="text-sm font-semibold text-data hover:text-ink" onclick={() => ($investmentSettings.initialAmount = Math.round(investments))}>
                Use my investment accounts: {formatMoney(investments)}
              </button>
            {/if}
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Return, % a year</span>
            <Input type="number" min="0" max="50" step="0.5" bind:value={$investmentSettings.annualReturn} />
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Years ahead</span>
            <Input type="number" min="1" max="60" bind:value={$investmentSettings.years} />
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Income growth, %</span>
            <Input type="number" min="-10" max="30" step="0.1" bind:value={$investmentSettings.incomeGrowth} />
          </label>
        </div>
        <p class="mt-3 text-[13px] text-subtle">7% is a common long-run assumption for a stock-heavy portfolio, before inflation. It isn't a promise.</p>
      {/if}

      <div class="mt-10 flex flex-wrap items-center gap-3 border-t border-line pt-5">
        {#if index > 0}<Button variant="outline" size="lg" onclick={back}>Back</Button>{/if}
        <a href="/" class="ml-auto text-sm font-semibold text-subtle hover:text-ink">Skip for now</a>
        <Button size="lg" onclick={next} disabled={finishing}>
          {index === steps.length - 1 ? (finishing ? "Saving…" : "Go to my overview") : "Continue"}
        </Button>
      </div>
    </div>
  </main>
</div>
