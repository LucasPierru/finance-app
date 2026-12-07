<svelte:options runes={true} />

<script lang="ts">
  import { cn } from "#lib/utils.ts";

  let { class: className = "", children }: { class?: string; children?: any } = $props();
</script>

<p class={cn("text-sm text-subtle", className)}>
  {@render children?.()}
</p>
