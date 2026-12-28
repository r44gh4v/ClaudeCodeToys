<script lang="ts">
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import ArrangeList, { type ArrangeItem } from "@/components/ArrangeList.svelte";
  import KeyCombo from "@/components/KeyCombo.svelte";
  import { Button } from "@/design-system";
  import { mergeOrder, moveId } from "@/lib/ordering";
  import { isDefaultLayout } from "@/lib/preferences";
  import { type PageGroup, alwaysInSidebar, groupTitles, pageId, pages } from "@/navigation/pages";
  import { preferences } from "@/stores/preferences.svelte";

  const ids = pages.map(pageId);
  const groupOf = new Map(pages.map((page) => [pageId(page), page.group]));
  const groups: PageGroup[] = ["overview", "configure", "extend", "workspace", "insight", "app"];
  // The two groups without a heading in the sidebar are named by where they sit.
  const groupNames: Record<PageGroup, string> = { ...groupTitles, overview: "At the top", app: "At the bottom" } as Record<PageGroup, string>;
  const listLabel = (group: PageGroup) =>
    group === "overview" ? "Pages at the top of the sidebar" : group === "app" ? "Pages at the bottom of the sidebar" : `Pages under ${groupNames[group]}`;

  const order = $derived(mergeOrder(ids, preferences.sidebar.order));
  const hidden = $derived(new Set(preferences.sidebar.hidden));
  const searchCombo = $derived(preferences.bindings.find((binding) => binding.action.id === "search")?.combo ?? null);

  function itemsOf(group: PageGroup): ArrangeItem[] {
    return order
      .filter((id) => groupOf.get(id) === group)
      .flatMap((id) => {
        const page = pages.find((candidate) => pageId(candidate) === id);
        if (!page) return [];
        const fixed = alwaysInSidebar.has(id) ? "Always shown" : undefined;
        return [{ id, title: page.title, icon: page.icon, shown: fixed !== undefined || !hidden.has(id), fixed }];
      });
  }

  function move(id: string, step: -1 | 1) {
    const group = groupOf.get(id);
    preferences.setLayout("sidebar", { order: moveId(order, id, step, (other) => groupOf.get(other) === group), hidden: [...preferences.sidebar.hidden] });
  }

  function toggle(id: string, shown: boolean) {
    const others = preferences.sidebar.hidden.filter((other) => other !== id);
    preferences.setLayout("sidebar", { order, hidden: shown ? others : [...others, id] });
  }
</script>

<div class="flex flex-col gap-3">
  <div class="flex items-start gap-3">
    <p class="text-fg-muted min-w-0 flex-1 text-xs">
      Put the pages in the order you use them, and hide the ones you never need. A hidden page can still be opened from search.
      {#if hidden.size > 0 && searchCombo}
        <span class="mt-1 flex flex-wrap items-center gap-1.5">To open a hidden page, press <KeyCombo combo={searchCombo} /> and type its name.</span>
      {/if}
    </p>
    {#if !isDefaultLayout(preferences.sidebar, ids)}
      <Button variant="outline" size="sm" onclick={() => preferences.resetLayout("sidebar")}><RotateCcw /> Reset sidebar</Button>
    {/if}
  </div>
  <!-- The lists bring the padding of a row, so they are drawn out to line up with the row's text. -->
  {#each groups as group (group)}
    {const items = $derived(itemsOf(group))}
    {#if items.length > 0}
      <div class="-mx-row-x">
        <h3 class="text-fg-subtle px-row-x -mb-1.5 pt-2 text-xs font-medium">{groupNames[group]}</h3>
        <ArrangeList
          {items}
          label={listLabel(group)}
          onmove={move}
          ontoggle={toggle}
          toggleLabel={(item) => `Show ${item.title} in the sidebar`}
        />
      </div>
    {/if}
  {/each}
</div>
