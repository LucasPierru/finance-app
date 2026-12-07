<svelte:options runes={true} />

<script lang="ts">
  import {
    revenues,
    costs,
    totalRevenue,
    totalCosts,
    incomeCategories,
    expenseCategories,
    removeRevenue,
    removeCost,
    updateRevenue,
    updateCost,
    type FinanceItem,
  } from "#lib/stores/finance.js";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { formatCurrency } from "#lib/utils/format.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { Select, SelectContent, SelectItem, SelectTrigger } from "#lib/components/ui/select/index.ts";

  type Variant = "income" | "expense";

  let { variant }: { variant: Variant } = $props();

  const items = $derived(variant === "income" ? $revenues : $costs);
  const total = $derived(variant === "income" ? $totalRevenue : $totalCosts);

  const copyByVariant: Record<Variant, { emptyMessage: string; amountClass: string; totalLabel: string }> = {
    income: {
      emptyMessage: "No income sources yet. Add one above.",
      amountClass: "text-ink",
      totalLabel: "Total Monthly Revenue",
    },
    expense: {
      emptyMessage: "No expenses yet. Add one above.",
      amountClass: "text-ink",
      totalLabel: "Total Monthly Costs",
    },
  };

  const copy = $derived(copyByVariant[variant]);
  const categoryOptions = $derived(variant === "income" ? incomeCategories : expenseCategories);

  let editingId = $state<string | null>(null);
  let editName = $state("");
  let editRawAmount = $state("");
  let editFrequency = $state<FinanceItem["frequency"]>("monthly");
  let editCategory = $state<string>("Other");

  function handleRemove(id: string) {
    if (variant === "income") {
      removeRevenue(id);
      return;
    }

    removeCost(id);
  }

  function startEditing(item: FinanceItem) {
    editingId = item.id;
    editName = item.name;
    editRawAmount = item.rawAmount;
    editFrequency = item.frequency;
    editCategory = item.category;
  }

  function cancelEditing() {
    editingId = null;
    editName = "";
    editRawAmount = "";
    editFrequency = "monthly";
    editCategory = "Other";
  }

  function saveEditing(id: string) {
    const normalizedName = editName.trim();
    const normalizedRawAmount = String(editRawAmount ?? "").trim();
    if (!normalizedName || !normalizedRawAmount) return;

    const updates = {
      name: normalizedName,
      rawAmount: normalizedRawAmount,
      frequency: editFrequency,
      category: editCategory,
    };

    if (variant === "income") {
      updateRevenue(id, updates);
    } else {
      updateCost(id, updates);
    }

    cancelEditing();
  }
</script>

<div class="bg-panel border border-line rounded-[10px] overflow-hidden">
  {#if items.length === 0}
    <div class="py-16 text-center">
      <div class="text-5xl mb-3 opacity-20">◎</div>
      <p class="text-subtle text-sm">{copy.emptyMessage}</p>
    </div>
  {:else}
    {#each items as item (item.id)}
      <div
        class="flex items-center justify-between px-5 py-4 border-b border-rule last:border-none hover:bg-panel-2 transition-colors"
      >
        {#if editingId === item.id}
          <div class="w-full grid grid-cols-1 md:grid-cols-12 gap-3 items-center">
            <Input bind:value={editName} class="md:col-span-3 h-11" />
            <Input bind:value={editRawAmount} type="number" class="md:col-span-2 h-11" />
            <div class="md:col-span-2 h-11">
              <Select type="single" bind:value={editFrequency}>
                <SelectTrigger class="w-full h-full">
                  {{ monthly: "Monthly", weekly: "Weekly", biweekly: "Every 2 weeks", yearly: "Yearly" }[editFrequency]}
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="monthly" label="Monthly" />
                  <SelectItem value="weekly" label="Weekly" />
                  {#if variant === "income"}
                    <SelectItem value="biweekly" label="Every 2 weeks" />
                  {/if}
                  <SelectItem value="yearly" label="Yearly" />
                </SelectContent>
              </Select>
            </div>
            <div class="md:col-span-2 h-11">
              <Select type="single" bind:value={editCategory}>
                <SelectTrigger class="w-full h-full">
                  {editCategory || "Category"}
                </SelectTrigger>
                <SelectContent>
                  {#each categoryOptions as option}
                    <SelectItem value={option} label={option} />
                  {/each}
                </SelectContent>
              </Select>
            </div>
            <div class="md:col-span-3 flex items-center gap-2 md:justify-end">
              <Button size="sm" onclick={() => saveEditing(item.id)}>Save</Button>
              <Button size="sm" variant="ghost" onclick={cancelEditing}>Cancel</Button>
            </div>
          </div>
        {:else}
          <div>
            <p class="text-sm font-medium text-ink">{item.name}</p>
            <p class="text-xs text-subtle mt-0.5">${item.rawAmount} · {item.frequency} · {item.category}</p>
          </div>
          <div class="flex items-center gap-2">
            <span class="text-base font-display font-semibold {copy.amountClass}"
              >{formatCurrency(item.amount)}<span class="text-xs font-normal text-subtle">/mo</span></span
            >
            <Button size="sm" variant="ghost" onclick={() => startEditing(item)}>Edit</Button>
            <Button size="icon" variant="outline" onclick={() => handleRemove(item.id)} aria-label="Delete entry"
              >✕</Button
            >
          </div>
        {/if}
      </div>
    {/each}
    <div class="flex justify-between items-center px-5 py-4 bg-panel-2">
      <span class="text-sm font-semibold text-subtle">{copy.totalLabel}</span>
      <span class="font-display text-lg font-semibold {copy.amountClass}">{formatCurrency(total)}</span>
    </div>
  {/if}
</div>
