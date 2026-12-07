<svelte:options runes={true} />

<script lang="ts">
  import type { HTMLLabelAttributes } from "svelte/elements";
  import { cn } from "#lib/utils.ts";

  let { class: className = "", children, ...restProps }: HTMLLabelAttributes & { class?: string } = $props();
</script>

<label class={cn("text-sm font-medium text-ink", className)} {...restProps}>
  {@render children?.()}
</label>
