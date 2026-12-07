<svelte:options runes={true} />

<script lang="ts">
  import { page } from "$app/state";
  import { tabItems } from "./nav";

  const path = $derived(page.url.pathname);
</script>

<nav
  aria-label="Main"
  class="fixed inset-x-0 bottom-0 z-[55] flex border-t border-line bg-panel px-1.5 pt-1.5 pb-[max(0.5rem,env(safe-area-inset-bottom))] md:hidden"
>
  {#each tabItems as entry (entry.href)}
    {@const active = entry.match(path)}
    <a
      href={entry.href}
      aria-current={active ? "page" : undefined}
      class="flex min-h-12 flex-1 flex-col items-center justify-center gap-0.5 rounded-[10px] text-[13px] {active
        ? 'bg-panel-2 font-bold text-ink'
        : 'font-medium text-subtle'}"
    >
      <entry.icon class="h-[22px] w-[22px]" strokeWidth={1.8} />
      <span>{entry.label}</span>
    </a>
  {/each}
</nav>
