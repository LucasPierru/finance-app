<svelte:options runes={true} />

<script lang="ts">
  import { accountKind } from "#lib/utils/accounts.ts";
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { authState, logout } from "#lib/stores/auth.ts";
  import { costs, investmentSettings, revenues } from "#lib/stores/finance.js";
  import { BASE_PROJECTION_FIELDS, DEFAULT_INVESTMENT_SETTINGS } from "#lib/utils/investment-settings.ts";
  import DeleteModal from "#lib/components/DeleteModal.svelte";
  import BankConnect from "#lib/components/BankConnect.svelte";
  import {
    bankError,
    bankLoading,
    bankState,
    disconnectBank,
    syncBankData,
  } from "#lib/stores/banking.ts";
  import { setTheme, theme, themeOptions } from "#lib/stores/theme.ts";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { LoaderCircle } from "lucide-svelte";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { formatDate } from "#lib/utils/date.ts";
  import { formatMoney } from "#lib/utils/money.ts";
  import { X } from "lucide-svelte";
  import type { CategoryRule } from "@finance-app/shared-types";
  import { httpDeleteCategoryRule } from "#lib/requests/transactions.ts";
  import { categoryIcon } from "#lib/utils/category-icons.ts";
  import { notify } from "#lib/stores/notifications.ts";

  function updateSettings() {
    investmentSettings.update((s) => ({ ...s }));
  }

  // Only the fields on this card; the projection page's scenarios and FI target are kept.
  function resetProjectionSettings() {
    investmentSettings.update((s) => {
      const next = { ...s };
      for (const key of BASE_PROJECTION_FIELDS) next[key] = DEFAULT_INVESTMENT_SETTINGS[key];
      return next;
    });
  }

  // Both data actions delete saved data, so each asks for confirmation first.
  type PendingAction = { title: string; description: string; confirmLabel: string; run: () => Promise<void> | void };
  let pendingAction = $state<PendingAction | null>(null);
  let confirmOpen = $state(false);
  let confirmBusy = $state(false);

  function askToConfirm(action: PendingAction) {
    pendingAction = action;
    confirmOpen = true;
  }

  async function runPendingAction() {
    if (!pendingAction) return;
    confirmBusy = true;
    try {
      await pendingAction.run();
    } finally {
      confirmBusy = false;
    }
  }

  function askClearIncome() {
    askToConfirm({
      title: "Delete all recurring income?",
      description:
        "This permanently deletes every recurring income entry you added by hand. Bank transactions aren't affected. This can't be undone.",
      confirmLabel: "Delete income",
      run: () => revenues.set([]),
    });
  }

  function askClearExpenses() {
    askToConfirm({
      title: "Delete all recurring expenses?",
      description:
        "This permanently deletes every recurring expense entry you added by hand. Bank transactions aren't affected. This can't be undone.",
      confirmLabel: "Delete expenses",
      run: () => costs.set([]),
    });
  }

  function askDisconnect(itemId: string, institutionName: string | null) {
    const bank = institutionName ?? "this bank";
    askToConfirm({
      title: `Disconnect ${bank}?`,
      description: `Syncing stops, and ${bank}'s accounts and imported transactions are deleted from Runway, including any categories you set on them. You can connect it again later, but your edits won't come back.`,
      confirmLabel: "Disconnect",
      // A failure is shown in the bank card's error message.
      run: () => disconnectBank(itemId).catch(() => {}),
    });
  }


  // Phone ("More" tab): who's signed in, and one row per section with what it's set to.
  const userName = $derived($authState.user?.name || $authState.user?.email || "");
  // "Alex Tremblay" → AT; without a name, the email's first letter.
  const initials = $derived(
    ($authState.user?.name || userName.slice(0, 1))
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((part) => part[0]?.toUpperCase())
      .join(""),
  );
  // Rules saved by "Also change similar transactions". null when they couldn't be loaded.
  let rules = $state<CategoryRule[] | null>(page.data.categoryRules ?? null);

  function ruleTarget(rule: CategoryRule): string {
    const category = rule.categoryName
      ? `${rule.categoryName}${rule.subCategoryName ? ` › ${rule.subCategoryName}` : ""}`
      : "No category";
    const extras = [rule.flow === "income" ? "income" : null, rule.isInternal ? "transfer, not counted" : null].filter(Boolean);
    return extras.length > 0 ? `${category} (${extras.join(", ")})` : category;
  }

  async function deleteRule(rule: CategoryRule) {
    const before = rules;
    rules = (rules ?? []).filter((r) => r.id !== rule.id);
    try {
      await httpDeleteCategoryRule(rule.id);
    } catch (error) {
      rules = before;
      notify(error instanceof Error ? error.message : "Couldn't delete the rule.");
    }
  }

  const signInCount = $derived($bankState.connections.filter((c) => c.loginRequired).length);
  type MoreRow = { label: string; href: string; value: string; warn?: boolean };
  const moreRows = $derived<MoreRow[]>([
    {
      label: "Banks",
      href: "#banks",
      value:
        signInCount > 0
          ? `${signInCount} need${signInCount === 1 ? "s" : ""} sign-in`
          : $bankState.connections.length > 0
            ? `${$bankState.connections.length} connected`
            : "None yet",
      warn: signInCount > 0,
    },
    { label: "Category rules", href: "#rules", value: rules === null ? "" : `${rules.length}` },
    { label: "Appearance", href: "#appearance", value: themeOptions.find((o) => o.value === $theme)?.label ?? "" },
    {
      label: "Projection assumptions",
      href: "#projection",
      value: `${$investmentSettings.annualReturn}% · ${$investmentSettings.years} yrs`,
    },
    { label: "Your data", href: "#data", value: "" },
  ]);

  async function handleLogout() {
    await logout();
    await goto("/login");
  }

  onMount(() => {
    if (page.data.initialBankState) {
      bankState.set(page.data.initialBankState);
    }
  });

</script>

{#snippet section(id: string, title: string, description: string)}
  <div class="md:pr-6">
    <h2 id={id} class="font-display text-lg font-semibold">{title}</h2>
    <p class="mt-1 text-sm text-subtle">{description}</p>
  </div>
{/snippet}

<div class="animate-fade-up">
  <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] md:text-[32px]">
    <span class="md:hidden">More</span><span class="max-md:hidden">Settings</span>
  </h1>

  <!-- Phones: profile and a short index of the sections below. -->
  <div class="mt-3.5 flex flex-col gap-3.5 md:hidden">
    {#if userName}
      <section class="flex items-center gap-3 rounded-[10px] bg-nav p-4 text-nav-text" aria-label="Signed in as">
        <span class="grid h-11 w-11 shrink-0 place-items-center rounded-full bg-nav-accent font-bold text-nav" aria-hidden="true">{initials}</span>
        <span class="min-w-0 flex-1">
          <span class="block truncate font-semibold">{$authState.user?.name || userName}</span>
          {#if $authState.user?.name}<span class="block truncate text-[13px] text-nav-muted">{$authState.user.email}</span>{/if}
        </span>
      </section>
    {/if}
    <nav aria-label="Settings sections" class="rounded-[10px] bg-panel px-4">
      {#each moreRows as row, i (row.href)}
        <a href={row.href} class="flex min-h-[50px] items-center justify-between gap-3 {i < moreRows.length - 1 ? 'border-b border-rule' : ''}">
          <span>{row.label}</span>
          <span class="text-sm whitespace-nowrap {row.warn ? 'font-semibold text-signal-text' : 'text-subtle'}">{row.value} ›</span>
        </a>
      {/each}
    </nav>
  </div>

  <div class="mt-5 divide-y divide-rule rounded-[10px] border border-line bg-panel max-md:border-0">
    <section id="banks" class="grid scroll-mt-4 gap-4 px-6 py-6 max-md:px-4 md:grid-cols-[260px_minmax(0,1fr)]" aria-labelledby="banks-title">
      {@render section("banks-title", "Banks", "Runway reads your accounts and transactions. It can't move money.")}
      <div class="min-w-0 space-y-4">
        {#if $bankError}
          <p class="rounded-md border border-signal-line bg-signal-soft px-3 py-2 text-sm font-medium text-signal-text">{$bankError}</p>
        {/if}

        {#each $bankState.connections as connection (connection.itemId)}
          <div class="rounded-md border border-line">
            <div class="flex flex-wrap items-center justify-between gap-3 border-b border-rule px-4 py-3">
              <div>
                <p class="font-semibold">{connection.institutionName ?? "Bank"}</p>
                <p class="text-[13px] text-subtle">Last sync {formatDate(connection.lastSyncAt)}</p>
              </div>
              <div class="flex gap-2">
                {#if connection.loginRequired}
                  <BankConnect itemId={connection.itemId} label="Reconnect" />
                {:else}
                  <Button variant="outline" onclick={() => syncBankData().catch(() => {})} disabled={$bankLoading}>
                    {#if $bankLoading}<LoaderCircle class="animate-spin" /> Syncing…{:else}Sync now{/if}
                  </Button>
                {/if}
                <Button variant="destructive" onclick={() => askDisconnect(connection.itemId, connection.institutionName)} disabled={$bankLoading}>
                  Disconnect
                </Button>
              </div>
            </div>
            {#if connection.loginRequired}
              <p class="flex items-start gap-2 border-b border-rule bg-signal-soft px-4 py-2.5 text-sm text-signal-text" role="alert">
                <span class="mt-1.5 h-2 w-2 shrink-0 rounded-full bg-signal" aria-hidden="true"></span>
                <span>{connection.institutionName ?? "This bank"} needs you to sign in again (a changed password or a new security step), so it isn't syncing. <strong>Reconnect</strong> keeps its history.</span>
              </p>
            {/if}
            {#if connection.accounts.length > 0}
              <ul>
                {#each connection.accounts as account (account.accountId)}
                  <li class="flex items-baseline justify-between gap-4 border-t border-rule px-4 py-2.5 first:border-t-0">
                    <span class="min-w-0">
                      <span class="block truncate font-medium">{account.name}{account.mask ? ` ··${account.mask}` : ""}</span>
                      <span class="block text-[13px] text-subtle">{accountKind(account.subtype ?? account.type)}{account.officialName ? ` · ${account.officialName}` : ""}</span>
                    </span>
                    <span class="tabular shrink-0 text-right">
                      <span class="block font-semibold">{account.currentBalance === null ? "—" : formatMoney(account.currentBalance, { currency: account.isoCurrencyCode, cents: true })}</span>
                      {#if account.availableBalance !== null && account.availableBalance !== account.currentBalance}
                        <span class="block text-[13px] text-subtle">{formatMoney(account.availableBalance, { currency: account.isoCurrencyCode, cents: true })} available</span>
                      {/if}
                    </span>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="px-4 py-3 text-sm text-subtle">No accounts yet. Use <strong>Sync now</strong>.</p>
            {/if}
          </div>
        {:else}
          <p class="text-sm text-subtle">{$bankLoading ? "Loading…" : "No bank connected yet."}</p>
        {/each}

        <BankConnect label={$bankState.connections.length > 0 ? "Connect another bank" : "Connect a bank"} />
      </div>
    </section>

    <section id="rules" class="grid scroll-mt-4 gap-4 px-6 py-6 max-md:px-4 md:grid-cols-[260px_minmax(0,1fr)]" aria-labelledby="rules-title">
      {@render section("rules-title", "Category rules", "New transactions from these merchants are sorted this way. Made when you tick “Also change similar transactions”.")}
      <div class="min-w-0">
        {#if rules === null}
          <p class="text-sm text-subtle">Couldn't load your rules. Reload the page to try again.</p>
        {:else if rules.length === 0}
          <p class="text-sm text-subtle">No rules yet. When you change a transaction's category, tick “Also change similar transactions” to sort that merchant the same way from now on.</p>
        {:else}
          <ul class="rounded-md border border-line">
            {#each rules as rule (rule.id)}
              {@const Icon = categoryIcon(rule.subCategoryName ?? rule.categoryName ?? "", rule.categoryName ?? undefined)}
              <li class="flex items-center gap-3 border-t border-rule py-1.5 pr-1.5 pl-4 first:border-t-0">
                <span class="min-w-0 flex-1 py-1">
                  <span class="block truncate font-medium">{rule.merchant}</span>
                  <span class="flex items-center gap-1.5 text-[13px] text-subtle">
                    <Icon class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                    <span class="truncate">{ruleTarget(rule)}</span>
                  </span>
                </span>
                <Button variant="ghost" size="icon" onclick={() => deleteRule(rule)} aria-label="Delete the rule for {rule.merchant}" title="Delete rule">
                  <X />
                </Button>
              </li>
            {/each}
          </ul>
          <p class="mt-2 text-[13px] text-subtle">Deleting a rule leaves the transactions it already sorted as they are.</p>
        {/if}
      </div>
    </section>

    <section id="appearance" class="grid scroll-mt-4 gap-4 px-6 py-6 max-md:px-4 md:grid-cols-[260px_minmax(0,1fr)]" aria-labelledby="appearance-title">
      {@render section("appearance-title", "Appearance", "Day, Night, or whatever your device uses. Saved on this device.")}
      <div>
        <div role="radiogroup" aria-labelledby="appearance-title" class="inline-flex flex-wrap rounded-md border border-line bg-panel-2 p-1">
          {#each themeOptions as option (option.value)}
            <button
              type="button"
              role="radio"
              aria-checked={$theme === option.value}
              onclick={() => setTheme(option.value)}
              class="h-9 rounded px-4 text-sm font-semibold {$theme === option.value ? 'bg-panel text-ink shadow-sm' : 'text-subtle hover:text-ink'}"
            >
              {option.label}
            </button>
          {/each}
        </div>
      </div>
    </section>

    <section id="projection" class="grid scroll-mt-4 gap-4 px-6 py-6 max-md:px-4 md:grid-cols-[260px_minmax(0,1fr)]" aria-labelledby="projection-title">
      {@render section("projection-title", "Projection defaults", "Saved to your account. The Projection page starts from these.")}
      <div>
        <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-3">
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Annual return, %</span>
            <Input type="number" bind:value={$investmentSettings.annualReturn} min="0" max="50" step="0.1" onchange={updateSettings} />
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Years</span>
            <Input type="number" bind:value={$investmentSettings.years} min="1" max="60" onchange={updateSettings} />
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Starting amount</span>
            <Input type="number" bind:value={$investmentSettings.initialAmount} min="0" onchange={updateSettings} />
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Dividends, %</span>
            <Input type="number" bind:value={$investmentSettings.dividendYield} min="0" max="20" step="0.1" onchange={updateSettings} />
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Income growth, %</span>
            <Input type="number" bind:value={$investmentSettings.incomeGrowth} min="-10" max="30" step="0.1" onchange={updateSettings} />
          </label>
          <label class="block space-y-1.5">
            <span class="text-sm font-medium">Spending growth, %</span>
            <Input type="number" bind:value={$investmentSettings.expenseGrowth} min="-10" max="30" step="0.1" onchange={updateSettings} />
          </label>
        </div>
        <div class="mt-4 flex flex-wrap gap-2">
          <Button onclick={updateSettings}>Save</Button>
          <Button variant="outline" onclick={resetProjectionSettings}>Reset to defaults</Button>
        </div>
      </div>
    </section>

    <section id="data" class="grid scroll-mt-4 gap-4 px-6 py-6 max-md:px-4 md:grid-cols-[260px_minmax(0,1fr)]" aria-labelledby="data-title">
      {@render section("data-title", "Your data", "Delete the regular income and expenses you entered by hand. Bank transactions aren't affected.")}
      <div class="flex flex-wrap items-start gap-2">
        <Button variant="destructive" onclick={askClearIncome}>Delete all income entries</Button>
        <Button variant="destructive" onclick={askClearExpenses}>Delete all expense entries</Button>
      </div>
    </section>
  </div>

  <!-- The sidebar has sign out on larger screens; phones have no sidebar. -->
  <button
    type="button"
    onclick={handleLogout}
    class="mt-3.5 h-12 w-full rounded-[10px] border border-control bg-panel font-semibold text-ink md:hidden"
  >
    Sign out
  </button>
</div>

<DeleteModal
  bind:open={confirmOpen}
  title={pendingAction?.title}
  description={pendingAction?.description}
  confirmLabel={pendingAction?.confirmLabel}
  loadingLabel="Working…"
  loading={confirmBusy}
  onconfirm={runPendingAction}
/>
