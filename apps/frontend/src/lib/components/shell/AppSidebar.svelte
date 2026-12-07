<svelte:options runes={true} />

<script lang="ts">
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { LogOut } from "lucide-svelte";
  import { authState, logout } from "#lib/stores/auth.ts";
  import Logo from "./Logo.svelte";
  import { sidebarItems, sidebarSecondaryItems } from "./nav";

  const path = $derived(page.url.pathname);
  const name = $derived($authState.user?.name || $authState.user?.email || "");
  const initials = $derived(
    name
      .split(/[\s@.]+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((part) => part[0]?.toUpperCase())
      .join(""),
  );

  async function handleLogout() {
    await logout();
    await goto("/login");
  }
</script>

<nav
  aria-label="Main"
  class="sticky top-0 hidden h-screen w-60 shrink-0 flex-col gap-1 bg-nav px-3.5 py-6 text-nav-text md:flex"
>
  <a href="/" class="mb-5 flex items-center gap-2.5 px-2.5">
    <Logo />
    <span class="font-display text-xl font-semibold">Runway</span>
  </a>

  {#snippet item(entry: (typeof sidebarItems)[number])}
    {@const active = entry.match(path)}
    <a
      href={entry.href}
      aria-current={active ? "page" : undefined}
      class="flex h-11 items-center gap-3 rounded-lg px-3 {active
        ? 'bg-nav-active font-semibold text-[#06222e] dark:text-nav-text'
        : 'font-medium text-[#cfe6ee] hover:bg-white/5'}"
    >
      <entry.icon class="h-[18px] w-[18px]" strokeWidth={1.8} />
      <span>{entry.label}</span>
    </a>
  {/snippet}

  {#each sidebarItems as entry (entry.href)}
    {@render item(entry)}
  {/each}
  <div class="mx-2.5 my-3.5 h-px bg-nav-rule"></div>
  {#each sidebarSecondaryItems as entry (entry.href)}
    {@render item(entry)}
  {/each}

  <div class="mt-auto flex items-center gap-2.5 border-t border-nav-rule px-2.5 pt-4">
    <span
      class="grid h-[34px] w-[34px] shrink-0 place-items-center rounded-full bg-nav-accent text-sm font-bold text-[#06222e]"
      aria-hidden="true">{initials}</span
    >
    <span class="min-w-0 flex-1 leading-tight">
      <span class="block truncate font-medium">{$authState.user?.name ?? ""}</span>
      <span class="block truncate text-[13px] text-nav-muted">{$authState.user?.email ?? ""}</span>
    </span>
    <button
      type="button"
      onclick={handleLogout}
      disabled={$authState.loading}
      class="grid h-11 w-11 shrink-0 place-items-center rounded-lg text-nav-muted hover:bg-white/5 hover:text-nav-text"
      aria-label="Sign out"
      title="Sign out"
    >
      <LogOut class="h-[18px] w-[18px]" />
    </button>
  </div>
</nav>
