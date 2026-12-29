<!--
  The "..." menu of a row or of a page: what is used seldom.

    <RowMenu label={`More for ${rule}`} items={[
      { label: "Change", onselect: change },
      { label: "Export", onselect: save, unavailable: "Choose a project first." },
      { label: "Remove", onselect: remove, danger: true },
    ]} />

  - `label` names the button. Say what the menu is for, not only "More".
  - `boxed` draws the button like the other buttons of a page head.
  - An item with `unavailable` stays in the menu, is reached with the keyboard
    and shows the reason; choosing it does nothing.
  - Items with `danger` stand last, after a line.
  An item runs after the menu has closed and the button has the focus again,
  so that a dialog or a file chooser it opens gives the focus back to it.
-->
<script lang="ts" module>
  import type { Component } from "svelte";

  export interface RowMenuItem {
    label: string;
    onselect: () => void;
    icon?: Component;
    /** A second line under the label. */
    hint?: string;
    /** Why it cannot be chosen now. */
    unavailable?: string;
    /** It removes or resets something. */
    danger?: boolean;
    /** A line is drawn before it. */
    group?: boolean;
  }
</script>

<script lang="ts">
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import { cn } from "@/lib/cn";
  import { unavailableEntry } from "../menu";
  import { Button } from "../vendor/ui/button";
  import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../vendor/ui/dropdown-menu";

  interface Props {
    label: string;
    items: readonly RowMenuItem[];
    boxed?: boolean;
    disabled?: boolean;
    class?: string;
  }

  let { label, items, boxed = false, disabled = false, class: className }: Props = $props();

  const ordered = $derived([...items.filter((item) => !item.danger), ...items.filter((item) => item.danger)]);

  let trigger = $state<HTMLElement | null>(null);
  let open = $state(false);
  let chosen: (() => void) | undefined;

  // The menu hangs on its button. A list that arrives above the row can push both out of the
  // window, where the menu cannot be used: the button is brought back into view.
  $effect(() => {
    if (!open || !trigger || typeof IntersectionObserver === "undefined") return;
    const button = trigger;
    const seen = new IntersectionObserver(([entry]) => {
      if (entry && !entry.isIntersecting) button.scrollIntoView({ block: "nearest" });
    });
    seen.observe(button);
    return () => seen.disconnect();
  });

  // Tab leaves a menu. The primitive stays open when its button is the last stop on the page.
  function leaving(event: KeyboardEvent) {
    if (event.key === "Tab") setTimeout(() => (open = false));
  }

  function closed(event: Event) {
    const run = chosen;
    chosen = undefined;
    if (!run) return;
    event.preventDefault();
    trigger?.focus({ preventScroll: true });
    run();
  }
</script>

<DropdownMenu bind:open>
  <DropdownMenuTrigger>
    {#snippet child({ props })}
      <Button
        {...props}
        bind:ref={trigger}
        variant={boxed ? "outline" : "ghost"}
        size={boxed ? "icon" : "icon-sm"}
        class={cn(className)}
        aria-label={label}
        title={label}
        {disabled}
        data-row-menu
      >
        <Ellipsis class="size-4.5" />
      </Button>
    {/snippet}
  </DropdownMenuTrigger>
  <DropdownMenuContent align="end" class="w-auto max-w-80 min-w-45" onkeydown={leaving} onCloseAutoFocus={closed}>
    {#each ordered as item, index (item.label)}
      {const Icon = $derived(item.icon)}
      {#if index > 0 && (item.group || (item.danger && !ordered[index - 1]!.danger))}<DropdownMenuSeparator />{/if}
      <DropdownMenuItem
        variant={item.danger && !item.unavailable ? "destructive" : "default"}
        {@attach unavailableEntry(item.unavailable !== undefined)}
        closeOnSelect={!item.unavailable}
        onSelect={() => {
          if (!item.unavailable) chosen = item.onselect;
        }}
      >
        {#if Icon}<Icon />{/if}
        <span class="min-w-0 flex-1">
          <span class={cn("block", item.unavailable && "text-fg-muted")}>{item.label}</span>
          {#if item.unavailable ?? item.hint}<span class="text-fg-subtle text-caption block">{item.unavailable ?? item.hint}</span>{/if}
        </span>
      </DropdownMenuItem>
    {/each}
  </DropdownMenuContent>
</DropdownMenu>
