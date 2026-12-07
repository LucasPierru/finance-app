<svelte:options runes={true} />

<script lang="ts">
  import { cn } from "#lib/utils.ts";

  let { class: className = "", children }: { class?: string; children?: any } = $props();
</script>

<div class={cn("p-5 pt-0", className)}>
  {@render children?.()}
</div>
