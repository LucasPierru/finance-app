<svelte:options runes={true} />

<script lang="ts">
  import { cn } from "$lib/utils";

  let { class: className = "", children } = $props<{ class?: string; children?: any }>();
</script>

<div class={cn("rounded-[10px] border border-line bg-panel text-ink", className)}>
  {@render children?.()}
</div>
