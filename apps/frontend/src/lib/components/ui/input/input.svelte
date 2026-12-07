<svelte:options runes={true} />

<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";
  import { cn } from "#lib/utils.ts";

  let {
    class: className = "",
    value = $bindable(),
    type = "text",
    ...restProps
  }: HTMLInputAttributes & {
    class?: string;
    value?: HTMLInputAttributes["value"];
  } = $props();
</script>

<input
  {type}
  bind:value
  class={cn(
    "flex h-11 w-full rounded-md border border-control bg-panel px-3 py-2 text-base text-ink placeholder:text-subtle/70 focus-visible:border-data focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-data disabled:cursor-not-allowed disabled:opacity-50",
    className,
  )}
  {...restProps}
/>
