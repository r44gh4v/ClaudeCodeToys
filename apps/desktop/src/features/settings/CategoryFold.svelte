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
    /** A "..." menu, before the arrow. */
    menu?: Snippet;
    /** The category's rows, shown when open. */
    children: Snippet;
  }

  let { title, count, changed = 0, open, ontoggle, menu, children }: Props = $props();

  const id = $props.id();
</script>

<div data-category>
  <div class="hover:bg-hover pr-row-x flex items-center gap-2">
    <h3 class="min-w-0 flex-1 text-base">
      <button
        type="button"
        class="pl-row-x flex min-h-[calc(var(--spacing)*7.5+var(--row-y)*1.5)] w-full flex-wrap items-center gap-x-2 py-2 text-left font-medium focus-visible:-outline-offset-2"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        onclick={ontoggle}
      >
        <span class="wrap-anywhere">{title}</span>
        {#if changed > 0}<span class="text-fg-subtle text-caption font-normal">{changed} changed</span>{/if}
        <span class="text-fg-subtle ml-auto pl-2 text-xs font-normal tabular-nums">{count} {count === 1 ? "setting" : "settings"}</span>
      </button>
    </h3>
    {#if open}{@render menu?.()}{/if}
    <!-- For the pointer. It takes no focus and says nothing: the name does both. -->
    <span class="text-fg-icon size-control-sm -mr-1.75 flex shrink-0 items-center justify-center" aria-hidden="true" onmousedown={(event) => event.preventDefault()} onclick={ontoggle}>
      <ChevronRight class={cn("size-icon transition-transform", open && "rotate-90")} />
    </span>
  </div>
  {#if open}
    <!-- The empty first child makes the first row one that follows something, so it gets its hairline too. -->
    <div {id} data-rows>
      <div aria-hidden="true"></div>
      {@render children()}
    </div>
  {/if}
</div>
