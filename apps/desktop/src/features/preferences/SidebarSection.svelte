<script lang="ts">
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import ArrangeList, { type ArrangeItem } from "@/components/ArrangeList.svelte";
  import KeyCombo from "@/components/KeyCombo.svelte";
  import { Button, Notice, Section } from "@/design-system";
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

<Section title="Sidebar" description="Put the pages in the order you use them, and hide the ones you never need. A hidden page can still be opened from search.">
  {#snippet aside()}
    {#if !isDefaultLayout(preferences.sidebar, ids)}
      <Button variant="outline" size="sm" onclick={() => preferences.resetLayout("sidebar")}><RotateCcw /> Reset sidebar</Button>
    {/if}
  {/snippet}
  {#if preferences.unreadable.includes("sidebar")}
    <div class="p-4">
      <Notice tone="warning" title="Your saved sidebar could not be read">
        The default order is in use, with every page shown. What was saved is kept until you change the sidebar here.
      </Notice>
    </div>
  {/if}
  {#if hidden.size > 0 && searchCombo}
    <p class="text-fg-muted flex flex-wrap items-center gap-1.5 px-4 py-3 text-xs">
      To open a hidden page, press <KeyCombo combo={searchCombo} /> and type its name.
    </p>
  {/if}
  {#each groups as group (group)}
    {const items = $derived(itemsOf(group))}
    {#if items.length > 0}
      <div>
        <h3 class="text-fg-subtle px-4 pt-3 pb-1 text-xs font-medium tracking-wide uppercase">{groupNames[group]}</h3>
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
</Section>
