<svelte:options runes={true} />

<script lang="ts">
  import { cn } from "#lib/utils.ts";

  let { class: className = "", children }: { class?: string; children?: any } = $props();
</script>

<h3 class={cn("font-display text-lg font-semibold leading-tight", className)}>
  {@render children?.()}
</h3>
