<svelte:options runes={true} />

<script lang="ts">
  import { cn } from "#lib/utils.ts";

  let { class: className = "", children }: { class?: string; children?: any } = $props();
</script>

<div class={cn("flex flex-col space-y-1.5 p-5", className)}>
  {@render children?.()}
</div>
