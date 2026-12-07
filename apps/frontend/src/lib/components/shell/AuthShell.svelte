<svelte:options runes={true} />

<script lang="ts">
  /** The sign-in and sign-up pages: the Runway story on an ink panel, the form on the right. */
  import type { Snippet } from "svelte";
  import Logo from "./Logo.svelte";

  let { title, intro, children }: { title: string; intro: string; children: Snippet } = $props();
</script>

<div class="grid min-h-full bg-canvas text-ink lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
  <aside class="hidden flex-col justify-between bg-nav p-12 text-nav-text lg:flex">
    <div class="flex items-center gap-2.5 font-display text-xl font-semibold"><Logo /> Runway</div>
    <span></span>
    <div class="max-w-md">
      <p class="font-display text-[40px] leading-[1.1] font-semibold tracking-[-0.02em]">See how far your money takes you.</p>
      <p class="mt-4 text-nav-muted">
        Your accounts, your spending against a plan, and what's left to invest, in one place. Runway reads your bank
        data; it can't move money.
      </p>
    </div>
  </aside>

  <main class="flex items-center justify-center px-5 py-12">
    <div class="w-full max-w-sm">
      <div class="mb-8 flex items-center gap-2.5 font-display text-xl font-semibold lg:hidden"><Logo onLight /> Runway</div>
      <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em]">{title}</h1>
      <p class="mt-1.5 text-subtle">{intro}</p>
      <div class="mt-7">{@render children()}</div>
    </div>
  </main>
</div>
