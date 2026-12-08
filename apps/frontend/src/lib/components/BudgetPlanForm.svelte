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
  import { toMonthly } from "#lib/utils/budget.ts";
  import { formatCurrency } from "#lib/utils/format.ts";
  import { inputNumber, type NumberInputValue } from "#lib/utils/number-input.ts";

  type Period = "weekly" | "biweekly" | "monthly" | "yearly";
  type Flow = "income" | "expense";

  interface ItemDraft {
    key: number;
    flow: Flow;
    /** Raw category or subcategory ID shown in the <select>. Resolved on submit. */
    selectValue: string;
    /** The limit (or expected income) per period. */
    amount: NumberInputValue;
    period: Period;
  }

  function blankItem(key: number, flow: Flow = "expense"): ItemDraft {
    return { key, flow, selectValue: "", amount: "", period: "monthly" };
  }

  function positive(value: NumberInputValue): number {
    const n = inputNumber(value);
    return n !== null && n > 0 ? n : 0;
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
            flow: item.flow ?? "expense",
            selectValue: toSelectValue(item.categoryId, item.subCategoryId),
            amount: String(item.amount),
            period: item.period as Period,
          }))
        : [blankItem(0)],
    ),
  );
  let error = $state<string | null>(null);
  let submitting = $state(false);

  $effect(() => {
    submitFn = handleSubmit;
    isSubmitting = submitting;
  });

  const incomeItems = $derived(items.filter((i) => i.flow === "income"));
  const expenseItems = $derived(items.filter((i) => i.flow === "expense"));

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
  const budgetNet = $derived(budgetMonthlyIncome - budgetMonthlyExpenses);

  function addItem(flow: Flow) {
    items = [...items, blankItem(nextKey, flow)];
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

    // Rows without an amount are skipped.
    const validItems = items.filter((item) => positive(item.amount) > 0);

    if (validItems.length === 0) {
      error = "Add at least one item with a valid amount.";
      return;
    }

    const planBody = {
      name: planName.trim(),
      items: validItems.map((item) => {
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
    <label for="plan-name" class="text-sm font-medium text-ink">Plan name</label>
    <Input id="plan-name" bind:value={planName} placeholder="e.g. Monthly 2026" />
  </div>

  <!-- Income items -->
  <div class="space-y-2">
    <div class="flex items-center gap-2">
      <span class="h-1.5 w-1.5 rounded-full bg-data"></span>
      <p class="text-sm font-medium text-ink">Income</p>
    </div>

    {#each incomeItems as item (item.key)}
      <div class="rounded-lg border border-line p-2.5 space-y-2 md:border-0 md:p-0 md:space-y-0 md:flex md:items-center md:gap-2">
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
            size="icon"
            class="shrink-0 text-signal-text hover:text-signal-text hover:bg-signal-soft"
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
      class="text-ink hover:text-ink hover:bg-panel-2 px-3"
    >
      <Plus class="h-4 w-4" />
      Add income
    </Button>
  </div>

  <!-- Divider -->
  <div class="border-t border-line"></div>

  <!-- Expense items -->
  <div class="space-y-2">
    <div class="flex items-center gap-2">
      <span class="h-1.5 w-1.5 rounded-full bg-signal"></span>
      <p class="text-sm font-medium text-ink">Expenses</p>
    </div>

    {#each expenseItems as item (item.key)}
      <div class="rounded-lg border border-line p-2.5 space-y-2 md:border-0 md:p-0 md:space-y-0 md:flex md:items-center md:gap-2">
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
            size="icon"
            class="shrink-0 text-signal-text hover:text-signal-text hover:bg-signal-soft"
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
      class="text-subtle hover:text-ink px-3"
    >
      <Plus class="h-4 w-4" />
      Add expense
    </Button>
  </div>

  <div class="border-t border-line"></div>

  <p class="text-[13px] text-subtle">
    Buffer funds and savings goals are on the <a href="/goals" class="font-semibold text-data hover:text-ink">Goals page</a>, shared by all your plans.
  </p>

  <!-- Net summary -->
  {#if budgetMonthlyIncome > 0 || budgetMonthlyExpenses > 0}
    <div class="flex items-center justify-between rounded-lg border border-line bg-canvas px-4 py-2.5 text-sm">
      <span class="text-subtle">
        Monthly net
      </span>
      <span class="font-semibold {budgetNet >= 0 ? 'text-ink' : 'text-signal-text'}">
        {budgetNet >= 0 ? "+" : ""}{budgetNet.toLocaleString("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 0 })} / mo
      </span>
    </div>
  {/if}

  {#if error}
    <p class="text-sm text-signal-text">{error}</p>
  {/if}

  {#if !hideActions}
    <div class="flex gap-3 pt-1">
      <Button onclick={handleSubmit} disabled={submitting} class="h-11 flex-1">
        {#if submitting}
          {isEditing ? "Saving…" : "Creating…"}
        {:else}
          {isEditing ? "Save changes" : "Create plan"}
        {/if}
      </Button>
      {#if oncancel}
        <Button onclick={oncancel} variant="outline" class="h-11 px-5">Cancel</Button>
      {/if}
    </div>
  {/if}
</div>
