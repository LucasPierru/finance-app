<svelte:options runes={true} />

<script lang="ts">
  /**
   * The bank's country and the button that opens Plaid Link. After a successful link the bank is
   * synced; errors land in `bankError`, which the page shows.
   *
   * With `itemId`, it reconnects that bank instead (Link's update mode, for a bank that wants the
   * user to sign in again): no country to pick, and nothing to exchange, since the bank keeps its
   * access token. Syncing afterwards clears its "sign in again" flag.
   */
  import { onMount } from "svelte";
  import { LoaderCircle } from "lucide-svelte";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Select, SelectContent, SelectItem, SelectTrigger } from "#lib/components/ui/select/index.ts";
  import { bankError, bankLoading, createPlaidLinkToken, exchangePublicToken, syncBankData } from "#lib/stores/banking.ts";
  import { errorMessage } from "#lib/stores/notifications.ts";

  let {
    label = "Connect a bank",
    itemId,
    onconnected,
  }: { label?: string; itemId?: string; onconnected?: () => void } = $props();

  const countries: Array<{ value: string; label: string }> = [
    { value: "CA", label: "Canada" },
    { value: "US", label: "United States" },
    { value: "GB", label: "United Kingdom" },
    { value: "FR", label: "France" },
    { value: "ES", label: "Spain" },
    { value: "IE", label: "Ireland" },
    { value: "NL", label: "Netherlands" },
    { value: "DE", label: "Germany" },
  ];
  let country = $state("CA");

  onMount(() => {
    const saved = localStorage.getItem("plaid_country");
    if (saved && countries.some((c) => c.value === saved)) country = saved;
  });

  function changeCountry(value: string) {
    country = value;
    localStorage.setItem("plaid_country", value);
  }

  async function ensurePlaidScriptLoaded(): Promise<boolean> {
    if (window.Plaid) return true;
    await new Promise<void>((resolve, reject) => {
      const existing = document.querySelector<HTMLScriptElement>('script[data-plaid="true"]');
      if (existing) {
        existing.addEventListener("load", () => resolve(), { once: true });
        existing.addEventListener("error", () => reject(new Error("Plaid script failed to load")), { once: true });
        return;
      }
      const script = document.createElement("script");
      script.src = "https://cdn.plaid.com/link/v2/stable/link-initialize.js";
      script.async = true;
      script.dataset.plaid = "true";
      script.onload = () => resolve();
      script.onerror = () => reject(new Error("Plaid script failed to load"));
      document.body.appendChild(script);
    });
    return Boolean(window.Plaid);
  }

  async function connect() {
    try {
      const linkToken = await createPlaidLinkToken(country, itemId);
      if (!(await ensurePlaidScriptLoaded()) || !window.Plaid) throw new Error("Plaid Link is not available");
      const handler = window.Plaid.create({
        token: linkToken,
        onSuccess: async (publicToken, metadata) => {
          const institutionName =
            typeof metadata === "object" && metadata && "institution" in metadata
              ? ((metadata as { institution?: { name?: string } }).institution?.name ?? null)
              : null;
          try {
            if (!itemId) await exchangePublicToken(publicToken, institutionName);
            await syncBankData();
            onconnected?.();
          } catch {
            // Both already put their error in bankError.
          }
        },
        onExit: (err) => {
          if (err && typeof err === "object") {
            const e = err as Record<string, unknown>;
            bankError.set(
              (typeof e.display_message === "string" && e.display_message) ||
                (typeof e.error_message === "string" && e.error_message) ||
                "Bank connection cancelled",
            );
          }
        },
      });
      handler.open();
    } catch (error) {
      bankError.set(errorMessage(error, "Couldn't open the bank connection window"));
    }
  }
</script>

{#if itemId}
  <Button onclick={connect} disabled={$bankLoading}>
    {#if $bankLoading}<LoaderCircle class="h-4 w-4 animate-spin" /> Connecting…{:else}{label}{/if}
  </Button>
{:else}
  <div class="flex flex-wrap items-end gap-3">
    <label class="block w-full space-y-1.5 sm:w-56">
      <span class="text-sm font-medium">Bank's country</span>
      <Select type="single" value={country} onValueChange={changeCountry}>
        <SelectTrigger class="w-full">{countries.find((c) => c.value === country)?.label ?? country}</SelectTrigger>
        <SelectContent>
          {#each countries as option (option.value)}
            <SelectItem value={option.value} label={option.label} />
          {/each}
        </SelectContent>
      </Select>
    </label>
    <Button onclick={connect} disabled={$bankLoading}>
      {#if $bankLoading}<LoaderCircle class="h-4 w-4 animate-spin" /> Connecting…{:else}{label}{/if}
    </Button>
  </div>
{/if}
