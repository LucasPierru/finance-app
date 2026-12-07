<svelte:options runes={true} />

<script lang="ts">
  import { page } from "$app/state";
  import { LayoutDashboard, TrendingUp, LineChart, ArrowLeftRight, Settings, PiggyBank } from "lucide-svelte";
  import { goto } from "$app/navigation";
  import { authState, logout } from "#lib/stores/auth.ts";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Label } from "#lib/components/ui/label/index.ts";
  import { Select, SelectContent, SelectItem, SelectTrigger } from "#lib/components/ui/select/index.ts";
  import { setTheme, theme, type ThemeName } from "#lib/stores/theme.ts";
  import { formatCurrency } from "#lib/utils/format.ts";

  let { monthlySurplus }: { monthlySurplus: number } = $props();

  const navItems = [
    { label: "Overview", path: "/", icon: LayoutDashboard },
    { label: "Budget", path: "/budget", icon: PiggyBank },
    { label: "Projection", path: "/projection", icon: TrendingUp },
    { label: "Transactions", path: "/transactions", icon: ArrowLeftRight },
    { label: "Settings", path: "/settings", icon: Settings },
  ];

  const themeOptions: Array<{ value: ThemeName; label: string }> = [
    { value: "dark", label: "Dark" },
    { value: "light", label: "Light" },
    { value: "ocean", label: "Ocean" },
    { value: "forest", label: "Forest" },
    { value: "sunset", label: "Sunset" },
    { value: "midnight", label: "Midnight" },
  ];

  async function handleLogout() {
    await logout();
    await goto("/login");
  }
</script>

<aside
  class="hidden md:sticky md:top-0 md:flex md:h-screen md:w-72 md:shrink-0 md:flex-col md:bg-wf-sidebar md:[box-shadow:1px_0_0_0_var(--wf-border)]"
>
  <div class="flex items-center gap-2.5 border-b border-wf-border px-5 py-4">
    <div class="grid h-8 w-8 place-items-center rounded-lg bg-[#5b8dee]">
      <LineChart class="h-4 w-4 text-white" />
    </div>
    <p class="font-display text-lg font-semibold">WealthFlow</p>
  </div>

  <nav class="space-y-1.5 p-4">
    {#each navItems as item}
      <a
        href={item.path}
        class="flex items-center gap-2.5 rounded-lg px-3 py-2 text-sm font-medium transition-colors
        {(item.path === '/' ? page.url.pathname === '/' : page.url.pathname.startsWith(item.path))
          ? 'bg-wf-surface2 text-wf-text border border-wf-border'
          : 'text-wf-muted1 hover:bg-wf-surface2 hover:text-wf-text'}"
      >
        <item.icon class="h-4 w-4" />
        {item.label}
      </a>
    {/each}
  </nav>

  <div class="mt-auto p-4">
    <div class="mb-3 rounded-xl border border-wf-border bg-wf-surface p-4">
      <Label for="desktop-theme">Theme</Label>
      <div class="mt-2 h-10">
        <Select type="single" value={$theme} onValueChange={(v) => setTheme(v as ThemeName)}>
          <SelectTrigger class="w-full h-full">
            {themeOptions.find((o) => o.value === $theme)?.label ?? $theme}
          </SelectTrigger>
          <SelectContent>
            {#each themeOptions as option}
              <SelectItem value={option.value} label={option.label} />
            {/each}
          </SelectContent>
        </Select>
      </div>
    </div>

    <div class="rounded-xl border border-wf-border bg-wf-surface p-4">
      <p class="text-xs uppercase tracking-wider text-slate-500">Monthly Surplus</p>
      <p class="mt-1 font-display text-2xl font-semibold {monthlySurplus >= 0 ? 'text-emerald-400' : 'text-rose-400'}">
        {formatCurrency(monthlySurplus)}
      </p>
      <p class="mt-1 text-xs text-slate-500">Positive cash flow accelerates compounding.</p>
    </div>

    <div class="mt-3 rounded-xl border border-wf-border bg-wf-surface p-4">
      <p class="text-xs text-slate-500 mb-2">{$authState.user?.email ?? "Signed in"}</p>
      <Button class="w-full" variant="outline" onclick={handleLogout} disabled={$authState.loading}>Sign out</Button>
    </div>
  </div>
</aside>
