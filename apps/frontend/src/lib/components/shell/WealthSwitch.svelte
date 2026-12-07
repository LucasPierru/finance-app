<svelte:options runes={true} />

<script lang="ts">
  /** On phones, Net worth and Projection share the "Wealth" tab; this switches between them. */
  let { current }: { current: "net-worth" | "projection" } = $props();
</script>

<div class="flex flex-col gap-3.5 md:hidden">
  <p class="font-display text-[28px] leading-tight font-semibold" aria-hidden="true">Wealth</p>
  <nav class="flex rounded-[10px] border border-line bg-panel-2 p-[3px]" aria-label="Wealth">
    {#each [{ id: "net-worth", href: "/net-worth", l: "Net worth" }, { id: "projection", href: "/projection", l: "Projection" }] as item (item.id)}
      <a
        href={item.href}
        aria-current={current === item.id ? "page" : undefined}
        class="flex-1 rounded-lg p-2 text-center {current === item.id ? 'bg-panel font-semibold text-ink shadow-[0_1px_0_var(--color-line)]' : 'text-subtle'}"
      >{item.l}</a>
    {/each}
  </nav>
</div>
