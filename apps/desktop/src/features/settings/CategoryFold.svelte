<!--
  One category under "More categories": a row with its name and how many
  settings it holds, which opens in place. It stands in a Section's card. Like
  a Row, the name is the button and the arrow is for the pointer.
-->
<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    title: string;
    count: number;
    /** How many of them a settings file holds. */
    changed?: number;
    open: boolean;
    ontoggle: () => void;
    /** One line under the name of an open category, about all of its rows. */
    note?: string;
    /** A "..." menu, before the arrow. */
    menu?: Snippet;
    /** The category's rows, shown when open. */
    children: Snippet;
  }

  let { title, count, changed = 0, open, ontoggle, note, menu, children }: Props = $props();

  const id = $props.id();
</script>

<div data-category>
  <!-- An open category's name stands on a band, so that it cannot be taken for one of its rows. -->
  <div class={cn(open ? "bg-sunken rounded-t-[inherit] font-semibold" : "hover:bg-hover rounded-[inherit] font-medium")}>
    <div class="pr-row-x flex items-center gap-2">
      <h3 class="min-w-0 flex-1 text-base">
        <button
          type="button"
          class="pl-row-x flex min-h-[calc(var(--spacing)*7.5+var(--row-y)*1.5)] w-full flex-wrap items-center gap-x-2 py-2 text-left focus-visible:-outline-offset-2"
          aria-expanded={open}
          aria-controls={open ? id : undefined}
          onclick={ontoggle}
        >
          <span class="wrap-anywhere">{title}</span>
          {#if changed > 0}<span class="text-fg-muted text-caption font-normal">{changed} changed</span>{/if}
          <span class="text-fg-muted ml-auto pl-2 text-xs font-normal tabular-nums">{count} {count === 1 ? "setting" : "settings"}</span>
        </button>
      </h3>
      <!-- The menu's room is kept in every heading, so that the counts stand in one line. -->
      <span class="size-control-sm flex shrink-0 items-center justify-center">{#if open}{@render menu?.()}{/if}</span>
      <!-- For the pointer. It takes no focus and says nothing: the name does both. -->
      <span class="text-fg-icon size-control-sm -mr-1.75 flex shrink-0 items-center justify-center" aria-hidden="true" onmousedown={(event) => event.preventDefault()} onclick={ontoggle}>
        <ChevronRight class={cn("size-icon transition-transform", open && "rotate-90")} />
      </span>
    </div>
    {#if open && note}<p class="text-fg-muted px-row-x -mt-1 pb-3 text-xs font-normal">{note}</p>{/if}
  </div>
  {#if open}
    <!--
      The empty first child makes the first row one that follows something, so
      it gets its hairline too. These rows end a card only when the category is
      the card's last, so their corners are square otherwise.
    -->
    <div {id} class="[[data-category]:not(:last-child)>&>:last-child]:rounded-none!" data-rows>
      <div aria-hidden="true"></div>
      {@render children()}
    </div>
  {/if}
</div>
