<script lang="ts">
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import ArrangeList, { type ArrangeItem } from "@/components/ArrangeList.svelte";
  import { Button } from "@/design-system";
  import { mergeOrder, moveId } from "@/lib/ordering";
  import { isDefaultLayout } from "@/lib/preferences";
  import { overviewSections } from "@/navigation/overview";
  import { preferences } from "@/stores/preferences.svelte";

  const ids = overviewSections.map((section) => section.id);

  const order = $derived(mergeOrder(ids, preferences.dashboard.order));
  const hidden = $derived(new Set(preferences.dashboard.hidden));
  const items = $derived<ArrangeItem[]>(
    order.flatMap((id) => {
      const section = overviewSections.find((candidate) => candidate.id === id);
      return section ? [{ id, title: section.title, description: section.description, shown: !hidden.has(id) }] : [];
    }),
  );

  function move(id: string, step: -1 | 1) {
    preferences.setLayout("dashboard", { order: moveId(order, id, step), hidden: [...preferences.dashboard.hidden] });
  }

  function toggle(id: string, shown: boolean) {
    const others = preferences.dashboard.hidden.filter((other) => other !== id);
    preferences.setLayout("dashboard", { order, hidden: shown ? others : [...others, id] });
  }
</script>

<div class="flex flex-col gap-3">
  <div class="flex items-start gap-3">
    <p class="text-fg-muted min-w-0 flex-1 text-xs">Choose which sections the Overview shows, and in which order. Problems are always listed on the Diagnostics page too.</p>
    {#if !isDefaultLayout(preferences.dashboard, ids)}
      <Button variant="outline" size="sm" onclick={() => preferences.resetLayout("dashboard")}><RotateCcw /> Reset Overview</Button>
    {/if}
  </div>
  <div class="-mx-row-x">
    <ArrangeList {items} label="Sections of the Overview" onmove={move} ontoggle={toggle} toggleLabel={(item) => `Show “${item.title}” on the Overview`} />
  </div>
</div>
