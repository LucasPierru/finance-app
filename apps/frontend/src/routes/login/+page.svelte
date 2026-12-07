<svelte:options runes={true} />

<script lang="ts">
  import { goto } from "$app/navigation";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Input } from "#lib/components/ui/input/index.ts";
  import { Label } from "#lib/components/ui/label/index.ts";
  import AuthShell from "#lib/components/shell/AuthShell.svelte";
  import { authState, requestLoginCode, verifyLoginCode } from "#lib/stores/auth.ts";

  let email = $state("");
  let code = $state("");
  let codeRequested = $state(false);

  async function handleRequestCode() {
    try {
      await requestLoginCode(email);
      codeRequested = true;
    } catch {
      // The store holds the message shown above the button.
    }
  }

  async function handleVerifyCode() {
    try {
      await verifyLoginCode(email, code);
      // The first time, the setup comes before the overview.
      await goto($authState.user?.onboardingFinished === false ? "/welcome" : "/");
    } catch {
      // Shown from the store.
    }
  }
</script>

<AuthShell
  title={codeRequested ? "Check your email" : "Sign in"}
  intro={codeRequested ? `We sent a 6-digit code to ${email}. It works for a few minutes.` : "We'll email you a code. No password to remember."}
>
  <form
    class="space-y-4"
    onsubmit={(e) => {
      e.preventDefault();
      if (codeRequested) handleVerifyCode();
      else handleRequestCode();
    }}
  >
    {#if !codeRequested}
      <div class="space-y-1.5">
        <Label for="login-email">Email</Label>
        <Input id="login-email" type="email" autocomplete="email" bind:value={email} placeholder="you@example.com" required />
      </div>
    {:else}
      <div class="space-y-1.5">
        <Label for="login-code">Code</Label>
        <Input id="login-code" type="text" inputmode="numeric" autocomplete="one-time-code" bind:value={code} placeholder="123456" class="tabular text-lg tracking-[0.3em]" required />
      </div>
    {/if}

    {#if $authState.error}
      <p class="rounded-md border border-signal-line bg-signal-soft px-3 py-2 text-sm font-medium text-signal-text" role="alert">{$authState.error}</p>
    {/if}

    {#if !codeRequested}
      <Button type="submit" size="lg" class="w-full" disabled={!email || $authState.loading}>{$authState.loading ? "Sending…" : "Email me a code"}</Button>
    {:else}
      <Button type="submit" size="lg" class="w-full" disabled={!code || $authState.loading}>{$authState.loading ? "Checking…" : "Sign in"}</Button>
      <button type="button" class="w-full text-sm font-semibold text-data hover:text-ink" onclick={() => { codeRequested = false; code = ""; }}>Use another email</button>
    {/if}
  </form>

  <p class="mt-8 border-t border-line pt-5 text-sm text-subtle">
    New to Runway? <a href="/register" class="font-semibold text-data hover:text-ink">Create an account</a>
  </p>
</AuthShell>
