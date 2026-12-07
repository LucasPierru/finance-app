<svelte:options runes={true} />

<script lang="ts">
  import { X } from "lucide-svelte";
  import { dismissNotice, notices } from "#lib/stores/notifications.ts";
</script>

<!-- Above the mobile bottom navigation bar; bottom-right on desktop. -->
<div
  class="pointer-events-none fixed inset-x-0 bottom-[calc(5.5rem+env(safe-area-inset-bottom))] z-[70] flex flex-col items-center gap-2 px-4 md:bottom-6 md:items-end md:px-6"
>
  {#each $notices as notice (notice.id)}
    <div
      role={notice.kind === "error" ? "alert" : "status"}
      class="pointer-events-auto flex w-full max-w-sm items-start gap-3 rounded-lg border bg-popover px-4 py-3 text-sm text-popover-foreground shadow-lg {notice.kind ===
      'error'
        ? 'border-destructive/60'
        : 'border-emerald-500/50'}"
    >
      <p class="flex-1">{notice.message}</p>
      <button
        type="button"
        class="shrink-0 opacity-60 transition-opacity hover:opacity-100"
        onclick={() => dismissNotice(notice.id)}
        aria-label="Dismiss"
      >
        <X class="h-4 w-4" />
      </button>
    </div>
  {/each}
</div>
