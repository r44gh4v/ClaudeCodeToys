<!--
  The pages of the app, in groups that fold. The same list is the sidebar of a
  wide window and the drawer of a narrow one.
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { tick } from "svelte";
  import { cn } from "@/lib/cn";
  import { mergeOrder } from "@/lib/ordering";
  import { type PageDefinition, type PageGroup, alwaysInSidebar, findPage, groupTitles, pageId, pages } from "@/navigation/pages";
  import { router } from "@/navigation/router.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { readFolds, toggleFold } from "./folds";

  interface Props {
    /** Called when a page is chosen, so that a drawer can close. */
    onnavigate?: () => void;
    class?: string;
  }

  let { onnavigate, class: className }: Props = $props();

  const groups: PageGroup[] = ["overview", "configure", "extend", "workspace", "insight"];
  const uid = $props.id();

  // The pages in the order chosen on the Settings page, without the ones
  // hidden there. A hidden page is still reached through search.
  const shown = $derived.by(() => {
    const hidden = new Set(preferences.sidebar.hidden.filter((id) => !alwaysInSidebar.has(id)));
    return mergeOrder(pages.map(pageId), preferences.sidebar.order)
      .filter((id) => !hidden.has(id))
      .flatMap((id) => pages.find((page) => pageId(page) === id) ?? []);
  });
  const footer = $derived(shown.filter((page) => page.group === "app"));

  let folded = $state(readFolds());
  // The group of the open page is never folded, or the sidebar would not say where the user is.
  const currentGroup = $derived(findPage(router.location.path)?.group);
  const isOpen = (group: PageGroup) => group === currentGroup || !folded.includes(group);

  // A page opened by search or a shortcut may be further down than the list shows.
  let list = $state<HTMLElement | null>(null);
  $effect(() => {
    void router.location.path;
    if (!preferences.loaded) return;
    void tick().then(() => list?.querySelector('[aria-current="page"]')?.scrollIntoView({ block: "nearest" }));
  });
</script>

{#snippet entry(page: PageDefinition)}
  {const current = $derived(router.location.path === page.path)}
  <li>
    <a
      href={router.href(page.path)}
      onclick={() => onnavigate?.()}
      aria-current={current ? "page" : undefined}
      class={cn(
        "rounded-control h-nav flex items-center gap-2.75 px-2.5 whitespace-nowrap transition-colors focus-visible:-outline-offset-2",
        current ? "bg-nav-selected text-fg shadow-control ring-nav-selected-line font-medium ring-1" : "text-fg-muted hover:bg-hover hover:text-fg active:bg-active",
      )}
    >
      <page.icon class={cn("size-4.5 shrink-0", current ? "text-fg" : "text-fg-subtle")} />
      <span class="truncate">{page.title}</span>
    </a>
  </li>
{/snippet}

<nav aria-label="Main" class={cn("bg-sidebar pb-frame flex min-h-0 w-sidebar shrink-0 flex-col px-3 pt-0.5", className)}>
  <!-- The last few pixels fade, to say that the list goes on; scrolling keeps the focused entry clear of them. -->
  <div bind:this={list} class="-mx-3 min-h-0 flex-1 scroll-pb-6 overflow-y-auto mask-b-from-[calc(100%-1.5rem)] px-3 pt-0.5 pb-6 [scrollbar-width:none]">
    <!-- Drawn once the saved layout is known, so the pages do not jump about on start. -->
    {#each preferences.loaded ? groups : [] as group, index (group)}
      {const items = $derived(shown.filter((page) => page.group === group))}
      {#if items.length > 0}
        {const title = groupTitles[group]}
        {#if title}
          {const open = $derived(isOpen(group))}
          <!-- Two folded groups in a row sit close together. -->
          <div class={!open && index > 0 && !isOpen(groups[index - 1]!) ? "mt-0.5" : "mt-3"}>
            <button
              type="button"
              aria-expanded={open}
              aria-controls={`${uid}-${group}`}
              aria-disabled={group === currentGroup ? "true" : undefined}
              title={group === currentGroup ? "Stays open while one of its pages is shown" : undefined}
              onclick={() => {
                if (group !== currentGroup) folded = toggleFold(folded, group);
              }}
              class={cn(
                "text-fg-subtle rounded-sm flex h-8 w-full items-center gap-1.5 px-2.5 text-xs leading-[var(--type-sm-line)] font-medium focus-visible:-outline-offset-2",
                group !== currentGroup && "hover:bg-hover hover:text-fg",
              )}
            >
              <span>{title}</span>
              <ChevronDown class={cn("size-3.5 opacity-80 transition-transform", !open && "-rotate-90")} />
            </button>
            <ul id={`${uid}-${group}`} class="flex flex-col" hidden={!open}>
              {#each items as page (page.path)}{@render entry(page)}{/each}
            </ul>
          </div>
        {:else}
          <ul class="flex flex-col">
            {#each items as page (page.path)}{@render entry(page)}{/each}
          </ul>
        {/if}
      {/if}
    {/each}
  </div>

  {#if preferences.loaded && footer.length > 0}
    <ul class="border-line flex shrink-0 flex-col border-t pt-2">
      {#each footer as page (page.path)}{@render entry(page)}{/each}
    </ul>
  {/if}
</nav>
