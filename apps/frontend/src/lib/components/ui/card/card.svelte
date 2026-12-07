<svelte:options runes={true} />

<script lang="ts">
  import { cn } from "#lib/utils.ts";

  let { class: className = "", children }: { class?: string; children?: any } = $props();
</script>

<div class={cn("rounded-[10px] border border-line bg-panel text-ink", className)}>
  {@render children?.()}
</div>
