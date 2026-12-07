<svelte:options runes={true} />

<script lang="ts">
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { Select, SelectContent, SelectItem, SelectTrigger } from "#lib/components/ui/select/index.ts";
  import { httpPostBudgetPlan, httpPutBudgetPlan } from "#lib/requests/budget.ts";
  import { untrack } from "svelte";
  import { Plus, Trash2 } from "lucide-svelte";
  import type { BudgetPlan, FinanceCategory } from "@finance-app/shared-types";
  import CategorySelect from "#lib/components/CategorySelect.svelte";
  import { previewSetAside, toMonthly } from "#lib/utils/budget.ts";
  import { formatCurrency } from "#lib/utils/format.ts";

  type Period = "weekly" | "biweekly" | "monthly" | "yearly";
  type Flow = "income" | "expense";
  type Kind = "spending" | "buffer" | "goal";

  interface ItemDraft {
    key: number;
    kind: Kind;
    flow: Flow;
    /** Raw category or subcategory ID shown in the <select>. Resolved on submit. */
    selectValue: string;
    /** Spending: the limit per period. Buffer: the monthly contribution. Unused for goals. */
    amount: string;
    period: Period;
    /** Buffer and goal fields. */
    name: string;
    target: string;
    saved: string;
    /** Goal: `YYYY-MM`, from <input type="month">. */
    targetMonth: string;
  }

  function blankItem(key: number, kind: Kind, flow: Flow = "expense"): ItemDraft {
    return { key, kind, flow, selectValue: "", amount: "", period: "monthly", name: "", target: "", saved: "", targetMonth: "" };
  }

  function positive(value: string): number {
    const n = Number(value);
    return Number.isFinite(n) && n > 0 ? n : 0;
  }

  /** What a buffer or goal draft would set aside per month, as the server will compute it. */
  function draftSetAside(item: ItemDraft): number {
    if (item.kind === "spending") return 0;
    if (item.kind === "goal" && !item.targetMonth) return 0;
    return previewSetAside(item.kind, positive(item.amount), positive(item.target), positive(item.saved), item.targetMonth);
  }

  let {
    categories,
    editPlan = undefined,
    hideActions = false,
    submitFn = $bindable<(() => Promise<void>) | undefined>(undefined),
    isSubmitting = $bindable(false),
    oncreated,
    onupdated,
    oncancel,
  }: {
    categories: FinanceCategory[];
    editPlan?: BudgetPlan;
    hideActions?: boolean;
    submitFn?: (() => Promise<void>) | undefined;
    isSubmitting?: boolean;
    oncreated?: (plan: BudgetPlan) => void;
    onupdated?: (plan: BudgetPlan) => void;
    oncancel?: () => void;
  } = $props();

  const incomeCategories = $derived(categories.filter((c) => c.type === "income"));
  const expenseCategories = $derived(categories.filter((c) => c.type === "expense"));

  const isEditing = $derived(editPlan !== undefined);

  /** Encode an existing item's IDs into the flat select value. */
  function toSelectValue(categoryId: string | null, subCategoryId: string | null): string {
    return subCategoryId ?? categoryId ?? "";
  }

  /**
   * Given the raw select value, resolve the parent categoryId and optional subCategoryId
   * by searching through the appropriate category list.
   */
  function resolveIds(
    selectValue: string,
    flow: Flow,
  ): { categoryId: string | null; subCategoryId: string | null } {
    if (!selectValue) return { categoryId: null, subCategoryId: null };
    const cats = flow === "income" ? incomeCategories : expenseCategories;
    for (const cat of cats) {
      if (cat.subCategories.some((s) => s.id === selectValue)) {
        return { categoryId: cat.id, subCategoryId: selectValue };
      }
    }
    return { categoryId: selectValue, subCategoryId: null };
  }

  let planName = $state(untrack(() => editPlan?.name ?? ""));
  let nextKey = $state(untrack(() => (editPlan ? editPlan.items.length : 1)));
  let items = $state<ItemDraft[]>(
    untrack(() =>
      editPlan && editPlan.items.length > 0
        ? editPlan.items.map((item, i) => ({
            key: i,
            kind: (item.kind ?? "spending") as Kind,
            flow: item.flow ?? "expense",
            selectValue: toSelectValue(item.categoryId, item.subCategoryId),
            amount: item.kind === "goal" ? "" : String(item.amount),
            period: item.period as Period,
            name: item.name ?? "",
            target: item.targetAmount != null ? String(item.targetAmount) : "",
            saved: item.savedAmount ? String(item.savedAmount) : "",
            targetMonth: item.targetDate?.slice(0, 7) ?? "",
          }))
        : [blankItem(0, "spending")],
    ),
  );
  let error = $state<string | null>(null);
  let submitting = $state(false);

  $effect(() => {
    submitFn = handleSubmit;
    isSubmitting = submitting;
  });

  const incomeItems = $derived(items.filter((i) => i.kind === "spending" && i.flow === "income"));
  const expenseItems = $derived(items.filter((i) => i.kind === "spending" && i.flow === "expense"));
  const bufferItems = $derived(items.filter((i) => i.kind === "buffer"));
  const goalItems = $derived(items.filter((i) => i.kind === "goal"));
  const monthlySetAside = $derived(items.reduce((sum, i) => sum + draftSetAside(i), 0));

  const budgetMonthlyIncome = $derived(
    incomeItems.reduce((sum, i) => {
      const amt = Number(i.amount);
      return sum + (Number.isFinite(amt) && amt > 0 ? toMonthly(amt, i.period) : 0);
    }, 0),
  );
  const budgetMonthlyExpenses = $derived(
    expenseItems.reduce((sum, i) => {
      const amt = Number(i.amount);
      return sum + (Number.isFinite(amt) && amt > 0 ? toMonthly(amt, i.period) : 0);
    }, 0),
  );
  const budgetNet = $derived(budgetMonthlyIncome - budgetMonthlyExpenses - monthlySetAside);

  function addItem(flow: Flow, kind: Kind = "spending") {
    items = [...items, blankItem(nextKey, kind, flow)];
    nextKey += 1;
  }

  function removeItem(key: number) {
    if (items.length <= 1) return;
    items = items.filter((item) => item.key !== key);
  }

  async function handleSubmit() {
    error = null;
    if (!planName.trim()) {
      error = "Budget name is required.";
      return;
    }

    // Empty spending rows are skipped. A buffer or goal row with anything typed in is sent as is,
    // so the server can say what's missing instead of the row silently disappearing.
    const validItems = items.filter((item) =>
      item.kind === "spending"
        ? positive(item.amount) > 0
        : [item.name, item.target, item.saved, item.amount, item.targetMonth].some((v) => v.trim() !== ""),
    );

    if (validItems.length === 0) {
      error = "Add at least one item with a valid amount.";
      return;
    }

    const planBody = {
      name: planName.trim(),
      items: validItems.map((item) => {
        if (item.kind !== "spending") {
          return {
            kind: item.kind,
            name: item.name.trim() || null,
            targetAmount: item.target.trim() ? Number(item.target) : null,
            savedAmount: item.saved.trim() ? Number(item.saved) : 0,
            amount: item.kind === "buffer" && item.amount.trim() ? Number(item.amount) : undefined,
            targetDate: item.kind === "goal" ? item.targetMonth || null : null,
          };
        }
        const { categoryId, subCategoryId } = resolveIds(item.selectValue, item.flow);
        return {
          categoryId,
          subCategoryId,
          amount: Number(item.amount),
          period: item.period,
          flow: item.flow,
        };
      }),
    };

    submitting = true;
    try {
      if (isEditing && editPlan) {
        const plan = await httpPutBudgetPlan(editPlan.id, planBody);
        onupdated?.(plan);
      } else {
        const plan = await httpPostBudgetPlan(planBody);
        oncreated?.(plan);
      }
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : isEditing ? "Failed to update budget." : "Failed to create budget.";
    } finally {
      submitting = false;
    }
  }
</script>

<div class="space-y-5">
  <!-- Budget name -->
  <div class="space-y-1.5">
    <label for="plan-name" class="text-sm font-medium text-slate-300">Budget name</label>
    <Input id="plan-name" bind:value={planName} placeholder="e.g. Monthly Budget" />
  </div>

  <!-- Income items -->
  <div class="space-y-2">
    <div class="flex items-center gap-2">
      <span class="h-1.5 w-1.5 rounded-full bg-emerald-400"></span>
      <p class="text-sm font-medium text-slate-300">Income</p>
    </div>

    {#each incomeItems as item (item.key)}
      <div class="rounded-lg border border-[#252a3a] p-2.5 space-y-2 md:border-0 md:p-0 md:space-y-0 md:flex md:items-center md:gap-2">
        <CategorySelect
          categories={incomeCategories}
          bind:value={item.selectValue}
          placeholder="No category"
          class="w-full md:flex-[2] md:min-w-0"
        />
        <div class="flex items-center gap-2">
          <Input bind:value={item.amount} type="number" min="0" placeholder="Amount" class="flex-1 min-w-0 md:min-w-[80px] md:flex-1" />
          <div class="w-28 shrink-0 md:w-20 md:shrink-0">
            <Select type="single" bind:value={item.period}>
              <SelectTrigger class="w-full h-full">
                {{ monthly: "/ mo", biweekly: "/ 2wk", weekly: "/ wk", yearly: "/ yr" }[item.period]}
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="monthly" label="/ mo" />
                <SelectItem value="biweekly" label="/ 2wk" />
                <SelectItem value="weekly" label="/ wk" />
                <SelectItem value="yearly" label="/ yr" />
              </SelectContent>
            </Select>
          </div>
          <Button
            onclick={() => removeItem(item.key)}
            variant="ghost"
            size="icon-sm"
            class="shrink-0 text-rose-500 hover:text-rose-300 hover:bg-rose-950/40"
            aria-label="Remove item"
          >
            <Trash2 class="h-3.5 w-3.5" />
          </Button>
        </div>
      </div>
    {/each}

    <Button
      onclick={() => addItem("income")}
      variant="ghost"
      size="sm"
      class="text-emerald-500 hover:text-emerald-300 hover:bg-emerald-950/30 px-2"
    >
      <Plus class="h-4 w-4" />
      Add income
    </Button>
  </div>

  <!-- Divider -->
  <div class="border-t border-[#252a3a]"></div>

  <!-- Expense items -->
  <div class="space-y-2">
    <div class="flex items-center gap-2">
      <span class="h-1.5 w-1.5 rounded-full bg-rose-400"></span>
      <p class="text-sm font-medium text-slate-300">Expenses</p>
    </div>

    {#each expenseItems as item (item.key)}
      <div class="rounded-lg border border-[#252a3a] p-2.5 space-y-2 md:border-0 md:p-0 md:space-y-0 md:flex md:items-center md:gap-2">
        <CategorySelect
          categories={expenseCategories}
          bind:value={item.selectValue}
          placeholder="No category"
          class="w-full md:flex-[2] md:min-w-0"
        />
        <div class="flex items-center gap-2">
          <Input bind:value={item.amount} type="number" min="0" placeholder="Amount" class="flex-1 min-w-0 md:min-w-[80px] md:flex-1" />
          <div class="w-28 shrink-0 md:w-20 md:shrink-0">
            <Select type="single" bind:value={item.period}>
              <SelectTrigger class="w-full h-full">
                {{ monthly: "/ mo", biweekly: "/ 2wk", weekly: "/ wk", yearly: "/ yr" }[item.period]}
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="monthly" label="/ mo" />
                <SelectItem value="biweekly" label="/ 2wk" />
                <SelectItem value="weekly" label="/ wk" />
                <SelectItem value="yearly" label="/ yr" />
              </SelectContent>
            </Select>
          </div>
          <Button
            onclick={() => removeItem(item.key)}
            variant="ghost"
            size="icon-sm"
            class="shrink-0 text-rose-500 hover:text-rose-300 hover:bg-rose-950/40"
            aria-label="Remove item"
          >
            <Trash2 class="h-3.5 w-3.5" />
          </Button>
        </div>
      </div>
    {/each}

    <Button
      onclick={() => addItem("expense")}
      variant="ghost"
      size="sm"
      class="text-slate-400 hover:text-slate-200 px-2"
    >
      <Plus class="h-4 w-4" />
      Add expense
    </Button>
  </div>

  <div class="border-t border-[#252a3a]"></div>

  <!-- Buffer funds -->
  <div class="space-y-2">
    <div>
      <div class="flex items-center gap-2">
        <span class="h-1.5 w-1.5 rounded-full bg-sky-400"></span>
        <p class="text-sm font-medium text-slate-300">Buffer funds</p>
      </div>
      <p class="mt-0.5 text-xs text-slate-500">
        A small cushion for things that can't wait, like replacing a broken chair. You add to it every month until it's full.
      </p>
    </div>

    {#each bufferItems as item (item.key)}
      <div class="rounded-lg border border-[#252a3a] p-2.5 space-y-2">
        <div class="flex items-center gap-2">
          <Input bind:value={item.name} placeholder="Name, e.g. Small repairs" class="flex-1 min-w-0" aria-label="Fund name" />
          <Button
            onclick={() => removeItem(item.key)}
            variant="ghost"
            size="icon-sm"
            class="shrink-0 text-rose-500 hover:text-rose-300 hover:bg-rose-950/40"
            aria-label="Remove fund"
          >
            <Trash2 class="h-3.5 w-3.5" />
          </Button>
        </div>
        <div class="grid grid-cols-3 gap-2">
          <label class="space-y-1 text-xs text-slate-500">
            Target
            <Input bind:value={item.target} type="number" min="0" placeholder="500" />
          </label>
          <label class="space-y-1 text-xs text-slate-500">
            Saved so far
            <Input bind:value={item.saved} type="number" min="0" placeholder="0" />
          </label>
          <label class="space-y-1 text-xs text-slate-500">
            Add each month
            <Input bind:value={item.amount} type="number" min="0" placeholder="50" />
          </label>
        </div>
        {#if positive(item.target) > 0 && positive(item.saved) >= positive(item.target)}
          <p class="text-xs text-emerald-400">Full: nothing to add this month.</p>
        {/if}
      </div>
    {/each}

    <Button
      onclick={() => addItem("expense", "buffer")}
      variant="ghost"
      size="sm"
      class="text-sky-400 hover:text-sky-300 hover:bg-sky-950/30 px-2"
    >
      <Plus class="h-4 w-4" />
      Add buffer fund
    </Button>
  </div>

  <div class="border-t border-[#252a3a]"></div>

  <!-- Savings goals -->
  <div class="space-y-2">
    <div>
      <div class="flex items-center gap-2">
        <span class="h-1.5 w-1.5 rounded-full bg-violet-400"></span>
        <p class="text-sm font-medium text-slate-300">Savings goals</p>
      </div>
      <p class="mt-0.5 text-xs text-slate-500">
        Something you plan to buy in a few months. The app works out how much to put aside each month.
      </p>
    </div>

    {#each goalItems as item (item.key)}
      {@const perMonth = draftSetAside(item)}
      <div class="rounded-lg border border-[#252a3a] p-2.5 space-y-2">
        <div class="flex items-center gap-2">
          <Input bind:value={item.name} placeholder="Name, e.g. MacBook Pro" class="flex-1 min-w-0" aria-label="Goal name" />
          <Button
            onclick={() => removeItem(item.key)}
            variant="ghost"
            size="icon-sm"
            class="shrink-0 text-rose-500 hover:text-rose-300 hover:bg-rose-950/40"
            aria-label="Remove goal"
          >
            <Trash2 class="h-3.5 w-3.5" />
          </Button>
        </div>
        <div class="grid grid-cols-3 gap-2">
          <label class="space-y-1 text-xs text-slate-500">
            Price
            <Input bind:value={item.target} type="number" min="0" placeholder="2400" />
          </label>
          <label class="space-y-1 text-xs text-slate-500">
            Saved so far
            <Input bind:value={item.saved} type="number" min="0" placeholder="0" />
          </label>
          <label class="space-y-1 text-xs text-slate-500">
            Buy in
            <Input bind:value={item.targetMonth} type="month" />
          </label>
        </div>
        {#if positive(item.target) > 0 && item.targetMonth}
          <p class="text-xs {perMonth > 0 ? 'text-violet-300' : 'text-emerald-400'}">
            {perMonth > 0 ? `Put aside ${formatCurrency(perMonth)} / mo` : "Fully saved"}
          </p>
        {/if}
      </div>
    {/each}

    <Button
      onclick={() => addItem("expense", "goal")}
      variant="ghost"
      size="sm"
      class="text-violet-400 hover:text-violet-300 hover:bg-violet-950/30 px-2"
    >
      <Plus class="h-4 w-4" />
      Add savings goal
    </Button>
  </div>

  <!-- Net summary -->
  {#if budgetMonthlyIncome > 0 || budgetMonthlyExpenses > 0 || monthlySetAside > 0}
    <div class="flex items-center justify-between rounded-lg border border-[#252a3a] bg-[#0d0f14] px-4 py-2.5 text-sm">
      <span class="text-slate-500">
        Monthly net{#if monthlySetAside > 0}<span class="text-xs"> (after {formatCurrency(monthlySetAside)} set aside)</span>{/if}
      </span>
      <span class="font-semibold {budgetNet >= 0 ? 'text-emerald-400' : 'text-rose-400'}">
        {budgetNet >= 0 ? "+" : ""}{budgetNet.toLocaleString("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 0 })} / mo
      </span>
    </div>
  {/if}

  {#if error}
    <p class="text-sm text-rose-400">{error}</p>
  {/if}

  {#if !hideActions}
    <div class="flex gap-3 pt-1">
      <Button onclick={handleSubmit} disabled={submitting} class="h-10 flex-1">
        {#if submitting}
          {isEditing ? "Saving…" : "Creating…"}
        {:else}
          {isEditing ? "Save changes" : "Create budget"}
        {/if}
      </Button>
      {#if oncancel}
        <Button onclick={oncancel} variant="outline" class="h-10 px-5">Cancel</Button>
      {/if}
    </div>
  {/if}
</div>
