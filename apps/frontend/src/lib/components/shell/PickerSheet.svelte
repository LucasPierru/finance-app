<svelte:options runes={true} />

<script lang="ts" generics="T extends string">
  /**
   * A phone's way to choose one thing: a bottom sheet with a large row per option, the chosen one
   * ticked. Tapping a row chooses it and closes the sheet. Use it instead of a select on phones.
   */
  import type { Snippet } from "svelte";
  import { Check } from "lucide-svelte";
  import * as Drawer from "#lib/components/ui/drawer/index.ts";

  type PickerOption<V extends string = string> = { value: V; label: string; note?: string };

  let {
    open = $bindable(false),
    title,
    options,
    value,
    onselect,
    trailing,
    footer,
  }: {
    open?: boolean;
    title: string;
    options: PickerOption<T>[];
    value: T | null;
    onselect: (value: T) => void;
    /** Something after an option's label, e.g. a star button. */
    trailing?: Snippet<[PickerOption<T>]>;
    /** Actions under the list, e.g. "New plan". */
    footer?: Snippet;
  } = $props();

  function choose(next: T) {
    open = false;
    if (next !== value) onselect(next);
  }
</script>

<Drawer.Root bind:open>
  <Drawer.Content>
    <Drawer.Title class="px-4 pt-3 pb-1 font-display text-xl font-semibold">{title}</Drawer.Title>
    <div class="overflow-y-auto px-4 pb-[max(1.5rem,env(safe-area-inset-bottom))]">
      <ul role="listbox" aria-label={title}>
        {#each options as option (option.value)}
          {@const selected = option.value === value}
          <li class="flex items-center gap-2 border-b border-rule last:border-b-0" role="option" aria-selected={selected}>
            <button type="button" onclick={() => choose(option.value)} class="flex min-h-14 min-w-0 flex-1 items-center gap-3 text-left">
              <span class="min-w-0 flex-1">
                <span class="block truncate text-[16px] {selected ? 'font-semibold' : ''}">{option.label}</span>
                {#if option.note}<span class="block text-[13px] text-subtle">{option.note}</span>{/if}
              </span>
              {#if selected}<Check class="h-5 w-5 shrink-0 text-ink" aria-hidden="true" />{/if}
            </button>
            {@render trailing?.(option)}
          </li>
        {/each}
      </ul>
      {#if footer}<div class="mt-3 flex flex-col gap-2">{@render footer()}</div>{/if}
    </div>
  </Drawer.Content>
</Drawer.Root>
