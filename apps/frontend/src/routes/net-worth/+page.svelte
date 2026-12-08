<svelte:options runes={true} />

<script lang="ts">
  import { goto, refreshAll } from "$app/navigation";
  import type { ManualAsset, NetWorthAccount } from "@finance-app/shared-types";
  import * as Dialog from "#lib/components/ui/dialog/index.ts";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { Label } from "#lib/components/ui/label/index.ts";
  import WealthSwitch from "#lib/components/shell/WealthSwitch.svelte";
  import NetWorthChart from "#lib/components/net-worth/NetWorthChart.svelte";
  import { httpDeleteAsset, httpPostAsset, httpPutAsset } from "#lib/requests/netWorth.ts";
  import { accountKind } from "#lib/utils/accounts.ts";
  import { bankState } from "#lib/stores/banking.ts";
  import { errorMessage, notify } from "#lib/stores/notifications.ts";
  import { formatMoney } from "#lib/utils/money.ts";
  import type { PageData } from "./$types";
  import type { NetWorthView } from "./+page.server";

  let { data }: { data: PageData } = $props();

  const worth = $derived(data.netWorth);
  const history = $derived(worth?.history ?? []);
  const hasAnything = $derived(!!worth && (worth.accounts.length > 0 || worth.manual.length > 0));

  const VIEWS: { value: NetWorthView; label: string; long: string }[] = [
    { value: "1m", label: "1M", long: "Last month" },
    { value: "1y", label: "1Y", long: "Last year" },
    { value: "all", label: "All", long: "Everything" },
  ];
  function setView(view: NetWorthView) {
    if (view !== data.view) goto(`?range=${view}`, { replace: true, reset: false });
  }

  // The chart: 1M is the last 31 days of the year the server sent.
  const shown = $derived(data.view === "1m" ? history.slice(-31) : history);

  const iso = (d: Date) => d.toLocaleDateString("en-CA");
  const shortDate = (value: string) => new Date(`${value}T12:00:00`).toLocaleDateString("en-CA", { month: "short", day: "numeric" });
  const todayLabel = new Date().toLocaleDateString("en-CA", { month: "short", day: "numeric", year: "numeric" });

  /** Change from the first day on or after `from` to today, and that day (null without data). */
  function changeSince(from: string): { amount: number; since: string } | null {
    const start = history.find((p) => p.date >= from);
    if (!start || history.length < 2 || start === history[history.length - 1]) return null;
    return { amount: history[history.length - 1].total - start.total, since: start.date };
  }
  const yearAgo = $derived.by(() => {
    const d = new Date();
    d.setFullYear(d.getFullYear() - 1);
    return iso(d);
  });
  const monthStart = $derived.by(() => {
    const d = new Date();
    return iso(new Date(d.getFullYear(), d.getMonth(), 1));
  });
  // "in a year" only when the history reaches back a year; otherwise "since Jul 10".
  const yearChange = $derived(changeSince(yearAgo));
  const yearText = $derived(yearChange && (yearChange.since <= yearAgo ? "in a year" : `since ${shortDate(yearChange.since)}`));
  const monthChange = $derived(changeSince(monthStart));
  const bare = (v: number) => formatMoney(v, { bare: true });

  // ── Lists ──
  const syncedText = (at: string | null) => {
    if (!at) return "";
    const d = new Date(at);
    const sameDay = iso(d) === iso(new Date());
    return ` · synced ${sameDay ? d.toLocaleTimeString("en-CA", { hour: "numeric", minute: "2-digit" }) : d.toLocaleDateString("en-CA", { month: "short", day: "numeric" })}`;
  };
  const maskName = (a: NetWorthAccount) => `${a.name}${a.mask ? ` ..${a.mask}` : ""}`;

  type Row = { key: string; name: string; value: number; sub: string; item?: ManualAsset; account?: NetWorthAccount };
  // Accounts of a bank that wants a new sign-in: their balance stops updating until it's reconnected.
  const signInNeeded = $derived(
    new Set($bankState.connections.filter((c) => c.loginRequired).flatMap((c) => c.accounts.map((a) => a.accountId))),
  );
  const needsSignIn = (r: Row) => Boolean(r.account && signInNeeded.has(r.account.accountId));

  const assetRows = $derived.by<Row[]>(() => {
    if (!worth) return [];
    const bank: Row[] = worth.accounts
      .filter((a) => !a.isDebt)
      .map((a) => ({ key: a.accountId, name: maskName(a), value: a.balance, sub: `${a.institutionName ?? "Bank"}${syncedText(a.syncedAt)}`, account: a }));
    const manual: Row[] = worth.manual
      .filter((m) => !m.isDebt)
      .map((m) => ({ key: m.id, name: m.name, value: m.value, sub: `Manual · valued ${shortDate(m.valueDate)}`, item: m }));
    return [...bank, ...manual].sort((a, b) => b.value - a.value);
  });
  const debtRows = $derived.by<Row[]>(() => {
    if (!worth) return [];
    const bank: Row[] = worth.accounts
      .filter((a) => a.isDebt)
      .map((a) => ({ key: a.accountId, name: maskName(a), value: a.balance, sub: `${a.institutionName ?? "Bank"} · ${accountKind(a.subtype ?? a.type).toLowerCase()}`, account: a }));
    const manual: Row[] = worth.manual
      .filter((m) => m.isDebt)
      .map((m) => ({ key: m.id, name: m.name, value: m.value, sub: `Manual · valued ${shortDate(m.valueDate)}`, item: m }));
    return [...bank, ...manual].sort((a, b) => b.value - a.value);
  });
  const share = (v: number) => (worth && worth.assets > 0 ? `${Math.round((v / worth.assets) * 100)}%` : "");

  // Phones: chequing and savings accounts are one line, like the prototype.
  const phoneAssetRows = $derived.by<Row[]>(() => {
    const cash = assetRows.filter((r) => r.account?.type === "depository");
    if (cash.length < 2) return assetRows;
    const others = assetRows.filter((r) => r.account?.type !== "depository");
    const total = cash.reduce((s, r) => s + r.value, 0);
    return [...others, { key: "cash", name: "Savings and chequing", value: total, sub: "" }].sort((a, b) => b.value - a.value);
  });

  // ── Add or edit something the bank doesn't cover ──
  let dialogOpen = $state(false);
  let editing = $state<ManualAsset | null>(null);
  let form = $state({ name: "", isDebt: false, value: "", valueDate: "" });
  let saving = $state(false);
  let formError = $state("");

  function openForm(item: ManualAsset | null) {
    editing = item;
    form = item
      ? { name: item.name, isDebt: item.isDebt, value: String(item.value), valueDate: item.valueDate }
      : { name: "", isDebt: false, value: "", valueDate: iso(new Date()) };
    formError = "";
    dialogOpen = true;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    formError = "";
    const body = { name: form.name, isDebt: form.isDebt, value: Number(form.value), valueDate: form.valueDate || undefined };
    try {
      if (editing) await httpPutAsset(editing.id, body);
      else await httpPostAsset(body);
      dialogOpen = false;
      await refreshAll();
    } catch (error) {
      formError = errorMessage(error);
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!editing) return;
    saving = true;
    try {
      await httpDeleteAsset(editing.id);
      dialogOpen = false;
      await refreshAll();
    } catch (error) {
      notify(errorMessage(error));
    } finally {
      saving = false;
    }
  }
</script>

<svelte:head><title>Net worth · Runway</title></svelte:head>

{#snippet viewSwitch(small: boolean)}
  <div class="inline-flex w-max rounded-lg border border-line bg-panel-2 p-[3px] text-sm" role="radiogroup" aria-label="Period">
    {#each VIEWS as v (v.value)}
      <button
        type="button"
        role="radio"
        aria-checked={data.view === v.value}
        aria-label={v.long}
        onclick={() => setView(v.value)}
        class="rounded-md {small ? 'px-3 py-1.5' : 'px-3.5 py-[7px]'} {data.view === v.value ? 'bg-panel font-semibold text-ink shadow-[0_1px_0_var(--color-line)]' : 'text-subtle hover:text-ink'}"
      >{v.label}</button>
    {/each}
  </div>
{/snippet}

{#snippet change()}
  {#if yearChange}
    {yearChange.amount >= 0 ? "Up" : "Down"} <b class="tabular">{formatMoney(Math.abs(yearChange.amount))}</b> {yearText}
  {/if}
{/snippet}

{#snippet row(r: Row, withShare: boolean, debt: boolean)}
  {@const content = `${debt ? "−" : ""}${bare(r.value)}`}
  {#if r.item}
    <button type="button" class="grid w-full grid-cols-[minmax(0,1fr)_auto] gap-x-4 gap-y-0.5 border-t border-rule py-3 text-left hover:text-data" onclick={() => openForm(r.item ?? null)}>
      <span class="truncate font-medium">{r.name}</span><span class="tabular text-right font-medium">{content}</span>
      <span class="text-[13px] text-subtle">{r.sub}</span><span class="text-right text-[13px] text-subtle">{withShare ? share(r.value) : ""}</span>
    </button>
  {:else}
    <div class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-4 gap-y-0.5 border-t border-rule py-3">
      <span class="truncate font-medium">{r.name}</span><span class="tabular text-right font-medium">{content}</span>
      {#if needsSignIn(r)}
        <a href="/settings" class="text-[13px] font-semibold text-signal-text">Needs sign-in · Reconnect</a>
      {:else}
        <span class="text-[13px] text-subtle">{r.sub}</span>
      {/if}<span class="text-right text-[13px] text-subtle">{withShare ? share(r.value) : ""}</span>
    </div>
  {/if}
{/snippet}

{#snippet addPanel()}
  <section class="flex flex-col gap-2.5 rounded-[10px] bg-nav px-6 py-5 text-nav-text" aria-labelledby="add-title">
    <h2 id="add-title" class="font-semibold">Add what the bank can’t see</h2>
    <p class="text-sm text-nav-muted">A car, a group RRSP at work, a loan from family. Give it a value and the date it’s from; update it when it changes.</p>
    <button type="button" class="h-11 self-start rounded-md bg-nav-text px-4 font-semibold text-nav hover:opacity-90" onclick={() => openForm(null)}>Add asset or debt</button>
  </section>
{/snippet}

<div class="flex flex-col gap-3.5 md:gap-5">
  <WealthSwitch current="net-worth" />

  {#if !worth}
    <h1 class="hidden font-display text-[32px] font-semibold md:block">Net worth</h1>
    <p class="rounded-[10px] border border-signal-line bg-signal-soft px-4 py-3 text-sm text-signal-text">
      Net worth couldn't be loaded. Try again in a moment.
    </p>
  {:else if !hasAnything}
    <section class="rounded-[10px] border border-line bg-panel px-6 py-6">
      <h1 class="text-[15px] font-semibold text-subtle">Net worth · {todayLabel}</h1>
      <p class="mt-1 font-display text-2xl font-semibold">Nothing to add up yet</p>
      <p class="mt-2 max-w-prose text-subtle">
        Connect a bank in Settings and its balances count here, day by day from then on. For anything a bank doesn't
        cover, like a car or a student loan, add it yourself.
      </p>
      <div class="mt-5 flex flex-wrap gap-3">
        <Button href="/settings">Connect a bank</Button>
        <Button variant="outline" onclick={() => openForm(null)}>Add asset or debt</Button>
      </div>
    </section>
  {:else}
    <!-- Total and chart -->
    <section class="flex flex-col gap-3 rounded-xl bg-panel p-4 md:rounded-[10px] md:border md:border-line md:p-6" aria-labelledby="nw-title">
      <div class="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 id="nw-title" class="sr-only text-[15px] font-semibold text-subtle md:not-sr-only">Net worth · {todayLabel}</h1>
          <p class="tabular font-display text-[44px] leading-[1.05] font-semibold tracking-[-0.02em] md:text-[64px] md:tracking-[-0.03em]">{formatMoney(worth.total)}</p>
          <p class="text-sm md:text-base">
            {@render change()}{#if monthChange}<span class="hidden md:inline">{yearChange ? " · " : ""}<b class="tabular">{formatMoney(monthChange.amount, { sign: "always" })}</b> this month</span>{/if}
          </p>
        </div>
        <div class="hidden md:block">{@render viewSwitch(false)}</div>
      </div>

      {#if shown.length > 1}
        <div class="hidden md:block"><NetWorthChart points={shown} /></div>
        <div class="md:hidden"><NetWorthChart points={shown} compact /></div>
      {:else}
        <p class="border-t border-rule pt-3 text-sm text-subtle">
          The history starts today. Each bank sync adds that day's balances, so the chart fills in from here.
        </p>
      {/if}
      <div class="md:hidden">{@render viewSwitch(true)}</div>
    </section>

    <!-- Desktop: assets beside debts and the add panel -->
    <div class="hidden flex-wrap items-start gap-5 md:flex">
      <section class="min-w-0 flex-[3_1_460px] rounded-[10px] border border-line bg-panel px-6 py-5" aria-labelledby="assets-title">
        <div class="flex items-baseline justify-between">
          <h2 id="assets-title" class="font-display text-xl font-semibold">Assets</h2>
          <b class="tabular">{bare(worth.assets)}</b>
        </div>
        <div class="mt-2">
          {#each assetRows as r (r.key)}{@render row(r, true, false)}{/each}
          {#if assetRows.length === 0}<p class="border-t border-rule py-3 text-sm text-subtle">Nothing yet.</p>{/if}
        </div>
      </section>
      <div class="flex min-w-0 flex-[2_1_320px] flex-col gap-5">
        <section class="rounded-[10px] border border-line bg-panel px-6 py-5" aria-labelledby="debts-title">
          <div class="flex items-baseline justify-between">
            <h2 id="debts-title" class="font-display text-xl font-semibold">Debts</h2>
            <b class="tabular">{worth.debts > 0 ? "−" : ""}{bare(worth.debts)}</b>
          </div>
          <div class="mt-2">
            {#each debtRows as r (r.key)}{@render row(r, false, true)}{/each}
            {#if debtRows.length === 0}<p class="border-t border-rule py-3 text-sm text-subtle">None. Nice.</p>{/if}
          </div>
        </section>
        {@render addPanel()}
      </div>
    </div>

    <!-- Phone: one list -->
    <section class="rounded-xl bg-panel px-4 py-1 md:hidden" aria-label="Assets and debts">
      <div class="flex justify-between pt-3 pb-1.5 text-sm text-subtle"><span>Assets</span><span class="tabular">{bare(worth.assets)}</span></div>
      {#each phoneAssetRows as r (r.key)}
        <svelte:element this={r.item ? "button" : "div"} type={r.item ? "button" : undefined} role={r.item ? undefined : "group"}
          class="flex w-full justify-between gap-2.5 border-t border-rule py-2.5 text-left"
          onclick={r.item ? () => openForm(r.item ?? null) : undefined}>
          <span><span class="block font-medium">{r.name}</span>{#if needsSignIn(r)}<a href="/settings" class="text-[13px] font-semibold text-signal-text">Needs sign-in · Reconnect</a>{:else if r.item}<span class="text-[13px] text-subtle">Manual · {shortDate(r.item.valueDate)}</span>{/if}</span>
          <span class="tabular">{bare(r.value)}</span>
        </svelte:element>
      {/each}
      {#if debtRows.length > 0}
        <div class="flex justify-between border-t border-line pt-3 pb-1.5 text-sm text-subtle"><span>Debts</span><span class="tabular">−{bare(worth.debts)}</span></div>
        {#each debtRows as r (r.key)}
          <svelte:element this={r.item ? "button" : "div"} type={r.item ? "button" : undefined} role={r.item ? undefined : "group"}
            class="flex w-full justify-between gap-2.5 border-t border-rule py-2.5 text-left last:pb-3"
            onclick={r.item ? () => openForm(r.item ?? null) : undefined}>
            <span><span class="block font-medium">{r.name}</span>{#if needsSignIn(r)}<a href="/settings" class="text-[13px] font-semibold text-signal-text">Needs sign-in · Reconnect</a>{/if}</span>
            <span class="tabular">−{bare(r.value)}</span>
          </svelte:element>
        {/each}
      {/if}
    </section>
    <div class="md:hidden">{@render addPanel()}</div>
    <a href="/projection" class="flex items-center justify-between rounded-xl bg-nav px-4 py-3.5 text-nav-text md:hidden">
      <span><span class="block text-[13px] text-nav-muted">Projection</span><span class="font-semibold">See where your savings take you</span></span>
      <span aria-hidden="true">›</span>
    </a>
  {/if}
</div>

<Dialog.Root bind:open={dialogOpen}>
  <Dialog.Content class="max-w-md">
    <Dialog.Header>
      <Dialog.Title>{editing ? `Edit ${editing.name}` : "Add asset or debt"}</Dialog.Title>
      <Dialog.Description>For what your banks don't show. Update the value when it changes.</Dialog.Description>
    </Dialog.Header>
    <form class="mt-2 flex flex-col gap-4" onsubmit={save}>
      <div class="inline-flex self-start rounded-md border border-line bg-panel-2 p-1" role="radiogroup" aria-label="Kind">
        {#each [{ debt: false, l: "Something I own" }, { debt: true, l: "Something I owe" }] as opt (opt.l)}
          <button
            type="button"
            role="radio"
            aria-checked={form.isDebt === opt.debt}
            onclick={() => (form.isDebt = opt.debt)}
            class="h-9 rounded px-3 text-sm font-semibold {form.isDebt === opt.debt ? 'bg-panel text-ink shadow-sm' : 'text-subtle hover:text-ink'}"
          >{opt.l}</button>
        {/each}
      </div>
      <div class="flex flex-col gap-1.5">
        <Label for="asset-name">Name</Label>
        <Input id="asset-name" bind:value={form.name} placeholder={form.isDebt ? "e.g. Student loan" : "e.g. Car"} required maxlength={120} />
      </div>
      <div class="grid grid-cols-2 gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="asset-value">{form.isDebt ? "Amount owed" : "Value"}</Label>
          <Input id="asset-value" type="number" min="0" step="0.01" inputmode="decimal" bind:value={form.value} required />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="asset-date">As of</Label>
          <Input id="asset-date" type="date" max={iso(new Date())} bind:value={form.valueDate} required />
        </div>
      </div>
      {#if formError}<p class="text-sm text-signal-text" role="alert">{formError}</p>{/if}
      <div class="flex flex-wrap items-center gap-3 border-t border-rule pt-4">
        {#if editing}
          <Button type="button" variant="destructive" disabled={saving} onclick={remove}>Delete</Button>
        {/if}
        <span class="flex-1"></span>
        <Button type="button" variant="outline" onclick={() => (dialogOpen = false)}>Cancel</Button>
        <Button type="submit" disabled={saving}>{saving ? "Saving…" : editing ? "Save" : "Add"}</Button>
      </div>
    </form>
  </Dialog.Content>
</Dialog.Root>
