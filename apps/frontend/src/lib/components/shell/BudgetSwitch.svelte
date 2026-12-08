<svelte:options runes={true} />

<script lang="ts">
  /** On phones, Budget and Goals share the "Budget" tab; this switches between them. */
  let { current }: { current: "budget" | "goals" } = $props();
</script>

<nav class="flex rounded-[10px] border border-line bg-panel-2 p-[3px] md:hidden" aria-label="Budget and goals">
  {#each [{ id: "budget", href: "/budget", l: "Budget" }, { id: "goals", href: "/goals", l: "Goals" }] as item (item.id)}
    <a
      href={item.href}
      aria-current={current === item.id ? "page" : undefined}
      class="flex-1 rounded-lg p-2 text-center {current === item.id ? 'bg-panel font-semibold text-ink shadow-[0_1px_0_var(--color-line)]' : 'text-subtle'}"
    >{item.l}</a>
  {/each}
</nav>
