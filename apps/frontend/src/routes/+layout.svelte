<svelte:options runes={true} />

<script lang="ts">
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import { get } from "svelte/store";
  import type { Snippet } from "svelte";
  import "../app.css";
  import AppSidebar from "#lib/components/shell/AppSidebar.svelte";
  import MobileTabBar from "#lib/components/shell/MobileTabBar.svelte";
  import { initializeAuth } from "#lib/stores/auth.ts";
  import { initializeTheme } from "#lib/stores/theme.ts";
  import { bankState as bankingStore, bankLoading, syncBankData } from "#lib/stores/banking.ts";
  import { hydrateFinanceState } from "#lib/stores/finance.ts";
  import PullToRefresh from "#lib/components/PullToRefresh.svelte";
  import Notices from "#lib/components/Notices.svelte";

  const SYNC_THROTTLE_MS = 60 * 60 * 1000;

  let { children }: { children: Snippet } = $props();
  const currentPathname = $derived(String(page.url.pathname));
  const isAuthRoute = $derived(currentPathname === "/login" || currentPathname === "/register");
  // Pages without the app's navigation: sign-in, sign-up and the first-run setup.
  const isFullScreen = $derived(isAuthRoute || currentPathname === "/welcome");

  // Load the saved income, expenses and settings into the stores every time the server sends them
  // (first load, and after each invalidation), on every page.
  let hydratedFrom: unknown = undefined;
  $effect(() => {
    if (isAuthRoute) return;
    const state = page.data.initialFinanceState;
    if (state === hydratedFrom) return;
    hydratedFrom = state;
    hydrateFinanceState(state);
  });


  function shouldSync(lastSyncAt: string | null): boolean {
    const lastSync = lastSyncAt ? new Date(lastSyncAt).getTime() : 0;
    return Date.now() - lastSync > SYNC_THROTTLE_MS;
  }

  onMount(() => {
    void (async () => {
      initializeTheme();
      await initializeAuth();

      const initial = page.data.initialBankState;
      if (initial?.connected) {
        const sessionKey = "plaid_synced";
        const syncedThisSession = sessionStorage.getItem(sessionKey) === "1";
        if (!syncedThisSession || shouldSync(initial.lastSyncAt)) {
          sessionStorage.setItem(sessionKey, "1");
          void syncBankData();
        }
      }
    })();

    function handleVisibilityChange() {
      if (document.visibilityState !== "visible") return;
      const state = get(bankingStore);
      if (!state.connected) return;
      if (shouldSync(state.lastSyncAt)) {
        void syncBankData();
      }
    }

    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () => document.removeEventListener("visibilitychange", handleVisibilityChange);
  });
</script>

<!-- Indeterminate progress bar while any bank sync is in progress -->
{#if $bankLoading}
  <div class="fixed top-0 left-0 right-0 z-[60] h-0.5 overflow-hidden bg-data-soft" aria-hidden="true">
    <div class="h-full bg-data animate-progress-bar"></div>
  </div>
{/if}

<Notices />

<div class="h-screen overflow-hidden bg-canvas font-sans text-ink">
  {#if isFullScreen}
    <main class="h-full w-full overflow-y-auto">{@render children?.()}</main>
  {:else}
    <div class="flex h-full">
      <AppSidebar />
      <MobileTabBar />
      <div class="w-full overflow-y-auto md:flex-1 md:overflow-x-hidden">
        <main
          class="w-full px-4 py-5 pt-[max(1.25rem,env(safe-area-inset-top))] pb-[calc(6rem+env(safe-area-inset-bottom))] md:px-[clamp(16px,3vw,40px)] md:py-7 md:pb-10"
        >
          <PullToRefresh onRefresh={syncBankData} disabled={!$bankingStore.connected}>
            {@render children?.()}
          </PullToRefresh>
        </main>
      </div>
    </div>
  {/if}
</div>
