<svelte:options runes={true} />

<script lang="ts">
  /**
   * The category field: a dropdown with a search box at the top. Typing filters the categories
   * and sub-categories by name and keyword ("uber" finds Transport › Rideshare). The value is a
   * category id or a sub-category id. On phones it opens as a bottom sheet (see app.css).
   */
  import type { FinanceCategory } from "@finance-app/shared-types";
  import { Check, ChevronDown, Search } from "lucide-svelte";
  import * as Popover from "#lib/components/ui/popover/index.ts";
  import { categoryIcon, type CategoryIcon } from "#lib/utils/category-icons.ts";

  let {
    categories,
    value = $bindable(""),
    placeholder = "Choose a category",
    onchange,
    class: className = "",
  }: {
    categories: FinanceCategory[];
    value?: string;
    placeholder?: string;
    onchange?: (value: string) => void;
    class?: string;
  } = $props();

  type Option = { value: string; label: string; name: string; sub: boolean; search: string; icon: CategoryIcon };

  let open = $state(false);
  let query = $state("");
  let active = $state(0);

  const normalize = (text: string) =>
    text
      .normalize("NFD")
      .replace(/\p{Diacritic}/gu, "")
      .toLowerCase();

  // Each category, then its sub-categories ("Food › Coffee"), searchable by name and keywords.
  const options = $derived<Option[]>(
    categories.flatMap((cat) => [
      { value: cat.id, label: cat.name, name: cat.name, icon: categoryIcon(cat.name), sub: false, search: normalize([cat.name, ...cat.keywords].join(" ")) },
      ...cat.subCategories.map((s) => ({
        value: s.id,
        label: `${cat.name} › ${s.name}`,
        name: s.name,
        icon: categoryIcon(s.name, cat.name),
        sub: true,
        search: normalize([cat.name, s.name, ...s.keywords].join(" ")),
      })),
    ]),
  );
  // Matches in the name come before matches in a keyword ("cof": Food › Coffee before Food).
  const shown = $derived.by(() => {
    const words = normalize(query).split(/\s+/).filter(Boolean);
    if (words.length === 0) return options;
    const inName = (o: Option) => words.every((w) => normalize(o.label).includes(w));
    const matches = options.filter((o) => words.every((w) => o.search.includes(w)));
    return [...matches.filter(inName), ...matches.filter((o) => !inName(o))];
  });
  const selected = $derived(options.find((o) => o.value === value));
  const selectedLabel = $derived(selected?.label);

  $effect(() => {
    void shown;
    active = 0;
  });
  $effect(() => {
    if (!open) query = "";
  });

  function choose(next: string) {
    value = next;
    onchange?.(next);
    open = false;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      active = Math.min(active + 1, shown.length - 1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      active = Math.max(active - 1, 0);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const option = shown[active];
      if (option) choose(option.value);
    }
  }
</script>

<div class={className}>
  <Popover.Root bind:open>
    <Popover.Trigger
      class="flex h-11 w-full items-center gap-2 rounded-md border border-control bg-panel px-3 text-left text-[15px] hover:bg-panel-2"
    >
      {#if selected}<selected.icon class="h-4 w-4 shrink-0 text-subtle" aria-hidden="true" />{/if}
      <span class="min-w-0 flex-1 truncate {selectedLabel ? 'text-ink' : 'text-subtle'}">{selectedLabel ?? placeholder}</span>
      <ChevronDown class="h-4 w-4 shrink-0 text-subtle" aria-hidden="true" />
    </Popover.Trigger>
    <Popover.Content align="start" class="w-(--bits-popover-anchor-width) min-w-64 gap-0 p-0">
      <label class="flex h-11 items-center gap-2 border-b border-line px-3">
        <Search class="h-4 w-4 shrink-0 text-subtle" aria-hidden="true" />
        <span class="sr-only">Search categories</span>
        <input
          bind:value={query}
          {onkeydown}
          type="text"
          inputmode="search"
          autocomplete="off"
          placeholder="Search"
          class="h-full w-full border-0 bg-transparent p-0 text-ink shadow-none outline-none placeholder:text-subtle focus:ring-0"
        />
      </label>
      <ul class="max-h-72 overflow-y-auto py-1 max-md:max-h-[55dvh]" role="listbox" aria-label="Categories">
        {#if placeholder && !query}
          <li>
            <button type="button" onclick={() => choose("")} class="flex min-h-10 w-full items-center px-3 text-left text-subtle hover:bg-panel-2">
              {placeholder}
            </button>
          </li>
        {/if}
        {#each shown as option, i (option.value)}
          <li role="option" aria-selected={option.value === value}>
            <button
              type="button"
              onclick={() => choose(option.value)}
              onmouseenter={() => (active = i)}
              class="flex min-h-10 w-full items-center gap-2 text-left max-md:min-h-12 {query || !option.sub ? 'px-3' : 'pr-3 pl-7'} {i === active && query ? 'bg-panel-2' : 'hover:bg-panel-2'} {option.sub ? '' : 'font-semibold'}"
            >
              <!-- Browsing: sub-categories indented under their category. Searching: the full name. -->
              <option.icon class="shrink-0 {option.sub && !query ? 'h-3.5 w-3.5 text-subtle' : 'h-4 w-4 text-ink'}" aria-hidden="true" />
              <span class="min-w-0 flex-1 truncate">{query ? option.label : option.name}</span>
              {#if option.value === value}<Check class="h-4 w-4 shrink-0" aria-hidden="true" />{/if}
            </button>
          </li>
        {:else}
          <li class="px-3 py-3 text-sm text-subtle">No category matches “{query.trim()}”.</li>
        {/each}
      </ul>
    </Popover.Content>
  </Popover.Root>
</div>
