<svelte:options runes={true} />

<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { ArrowLeft } from "lucide-svelte";
  import BudgetPlanForm from "#lib/components/BudgetPlanForm.svelte";
  import type { BudgetPlan, FinanceCategory } from "@finance-app/shared-types";

  const plan = $derived<BudgetPlan>(page.data.plan);
  const allCategories = $derived<FinanceCategory[]>(page.data.allCategories ?? []);

  function handleUpdated(_plan: BudgetPlan) {
    goto("/budget");
  }

  function handleCancel() {
    goto("/budget");
  }
</script>

<div class="animate-fade-up max-w-2xl space-y-5">
  <!-- Back link -->
  <a href="/budget" class="inline-flex items-center gap-1.5 text-sm font-semibold text-data hover:text-ink">
    <ArrowLeft class="h-4 w-4" />
    Budget
  </a>

  <div>
    <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em]">Edit {plan.name}</h1>
    <p class="mt-1 text-sm text-subtle">Change its lines, income, buffer funds and goals.</p>
  </div>

  <BudgetPlanForm categories={allCategories} editPlan={plan} onupdated={handleUpdated} oncancel={handleCancel} />
</div>
