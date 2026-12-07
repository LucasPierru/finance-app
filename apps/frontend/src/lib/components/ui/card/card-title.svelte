<svelte:options runes={true} />

<script lang="ts">
  import { cn } from "#lib/utils.ts";

  let { class: className = "", children }: { class?: string; children?: any } = $props();
</script>

<h3 class={cn("font-display text-base font-semibold leading-none tracking-tight", className)}>
  {@render children?.()}
</h3>
