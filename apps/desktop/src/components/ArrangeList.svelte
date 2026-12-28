<script lang="ts" module>
  import type { Component } from "svelte";

  export interface ArrangeItem {
    id: string;
    title: string;
    description?: string;
    icon?: Component<{ class?: string }>;
    /** False when the item is hidden. Ignored without `ontoggle`. */
    shown?: boolean;
    /** Why the item cannot be hidden. Shown instead of the switch. */
    fixed?: string;
  }
</script>

<script lang="ts">
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import { tick } from "svelte";
  import { Button, Switch } from "@/design-system";
  import { cn } from "@/lib/cn";

  /**
   * A list the user puts in order with "Move up" and "Move down" buttons,
   * and, with `ontoggle`, shows or hides items with a switch. Every control
   * is a button or a switch, so it all works from the keyboard. After a move
   * the focus stays with the item that moved, and the new place is announced.
   */
  interface Props {
    items: readonly ArrangeItem[];
    /** Accessible name of the list. */
    label: string;
    onmove: (id: string, step: -1 | 1) => void;
    ontoggle?: (id: string, shown: boolean) => void;
    /** Accessible name of an item's switch, such as "Show Usage in the sidebar". */
    toggleLabel?: (item: ArrangeItem) => string;
    class?: string;
  }

  let { items, label, onmove, ontoggle, toggleLabel = (item) => `Show ${item.title}`, class: className }: Props = $props();

  let list = $state<HTMLUListElement | null>(null);
  let announcement = $state("");

  async function move(item: ArrangeItem, step: -1 | 1) {
    onmove(item.id, step);
    await tick();
    const index = items.findIndex((other) => other.id === item.id);
    announcement = `${item.title} moved to place ${index + 1} of ${items.length}.`;
    // Keep the focus on the moved item: on the same button while it can
    // still move that way, otherwise on the other one.
    const row = [...(list?.querySelectorAll<HTMLElement>("[data-arrange-id]") ?? [])].find((element) => element.dataset.arrangeId === item.id);
    const same = row?.querySelector<HTMLButtonElement>(`[data-move="${step < 0 ? "up" : "down"}"]`);
    const other = row?.querySelector<HTMLButtonElement>(`[data-move="${step < 0 ? "down" : "up"}"]`);
    (same && !same.disabled ? same : other)?.focus();
  }
</script>

<ul bind:this={list} aria-label={label} class={className} data-rows>
  {#each items as item, index (item.id)}
    {const hidden = $derived(ontoggle !== undefined && item.shown === false)}
    <li data-arrange-id={item.id} class="px-row-x flex min-h-14 items-center gap-3 py-2">
      {#if item.icon}<item.icon class={cn("size-4 shrink-0", hidden ? "text-fg-subtle" : "text-fg-muted")} />{/if}
      <div class="min-w-0 flex-1">
        <div class={cn("truncate font-medium", hidden ? "text-fg-muted" : "text-fg")}>{item.title}</div>
        {#if item.description}<p class="text-fg-muted truncate text-xs">{item.description}</p>{/if}
      </div>
      {#if ontoggle}
        {#if item.fixed}
          <span class="text-fg-subtle shrink-0 text-xs">{item.fixed}</span>
        {:else}
          <span class="flex shrink-0 items-center" data-row-control>
            <Switch checked={item.shown !== false} aria-label={toggleLabel(item)} onCheckedChange={(checked) => ontoggle(item.id, checked)} />
          </span>
        {/if}
      {/if}
      <!-- An arrow has no box, so its glyph ends where the other controls do. -->
      <div class="-me-1.75 flex shrink-0 items-center gap-0.5">
        <Button variant="ghost" size="icon-sm" data-move="up" aria-label={`Move ${item.title} up`} disabled={index === 0} onclick={() => move(item, -1)}>
          <ArrowUp />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          data-move="down"
          aria-label={`Move ${item.title} down`}
          disabled={index === items.length - 1}
          onclick={() => move(item, 1)}
        >
          <ArrowDown />
        </Button>
      </div>
    </li>
  {/each}
</ul>
<p class="sr-only" aria-live="polite">{announcement}</p>
