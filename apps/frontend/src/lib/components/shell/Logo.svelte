<svelte:options runes={true} />

<script lang="ts">
  // Placeholder mark from the prototypes: a runway in perspective with its centre line.
  /** `onLight`: an ink tile, for light backgrounds (the sidebar and sign-in panel are ink). */
  let { size = 28, onLight = false }: { size?: number; onLight?: boolean } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 34 34" aria-hidden="true">
  <rect x="1" y="1" width="32" height="32" rx="8" fill={onLight ? "#06222e" : "#e3f3f8"} />
  <path d="M12 27 L15 7 M22 27 L19 7" stroke={onLight ? "#e3f3f8" : "#06222e"} stroke-width="2.4" stroke-linecap="round" />
  <path d="M17 25v-3M17 18v-3M17 11V9" stroke="#ff2e7e" stroke-width="2.4" stroke-linecap="round" />
</svg>
