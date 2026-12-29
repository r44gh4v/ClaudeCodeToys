<!--
  The frame of a page: one column of the reading width, with its head.

  Head: `title`, at most one sentence (`description`), at most two buttons
  and a "..." menu (`actions`). `level` takes the level sentence, right under
  the title; `toolbar` takes a search field and switches. `split` is for a
  list beside its editor (`ListDetail`), which is wider than the column.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";
  import { isSideBySide } from "../split.svelte";

  interface Props {
    title: string;
    /** One or two sentences under the title. */
    description?: string;
    /** Controls on the right of the header. */
    actions?: Snippet;
    /** The level sentence, under the title. */
    level?: Snippet;
    /** Controls under the header, such as filters. */
    toolbar?: Snippet;
    /** Use the full width instead of the reading width. */
    wide?: boolean;
    /** Wide enough for a list beside its editor, where the window is. */
    split?: boolean;
    children: Snippet;
  }

  let { title, description, actions, level, toolbar, wide = false, split = false, children }: Props = $props();

  let body = $state<HTMLElement>();
  let heading = $state<HTMLElement>();
  let bar = $state<HTMLElement>();
  /** True once the title has scrolled away, when the slim bar takes its place. */
  let slim = $state(false);
  /** Room the scrollbar takes on each side, which the slim bar leaves free. */
  let gutter = $state(0);

  let line = $state<HTMLElement>();
  let buttons = $state<HTMLElement>();
  /** True when the actions have no room beside the title. */
  let wrapped = $state(false);

  // Actions that do not fit beside the title go below the sentence, so that the
  // title stays with it. Widths decide, which the move itself does not change.
  $effect(() => {
    if (!line || !heading || !buttons || typeof ResizeObserver === "undefined") return;
    const [row, title, box] = [line, heading, buttons];
    let frame = 0;
    const measure = () => {
      const needed = title.getBoundingClientRect().width + (parseFloat(getComputedStyle(row).columnGap) || 0) + box.getBoundingClientRect().width;
      wrapped = needed > row.getBoundingClientRect().width + 0.05;
    };
    // A frame later: moving the actions changes the row's height, which an observer may not do to what it watches.
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(measure);
    });
    for (const part of [row, title, box]) observer.observe(part);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  });

  function onscroll() {
    if (!body || !heading || !bar) return;
    gutter = (body.offsetWidth - body.clientWidth) / 2;
    slim = body.scrollTop > 0 && heading.getBoundingClientRect().bottom <= bar.getBoundingClientRect().bottom;
  }

  // The reading width, centred. A card's rows are inset by the row padding, and the title lines up with them.
  const column = $derived(cn("mx-auto w-full", !wide && (split && isSideBySide() ? "max-w-split" : "max-w-column")));
  const inset = $derived(wide ? "" : "px-row-x");
</script>

<div class="relative h-full min-h-0" data-page>
  <!--
    The slim title bar. It repeats what the heading already says, so it is
    for the eye only: its words are drawn by the style sheet, and it holds
    no control.
  -->
  <div
    bind:this={bar}
    aria-hidden="true"
    data-slim-bar={slim ? "shown" : "hidden"}
    class={cn(
      "bg-sheet absolute top-0 left-0 z-20 flex h-(--page-bar) items-center px-6 transition-[opacity,visibility]",
      // The line runs on to the sheet's edge, over the room the scrollbar takes. A border, so that system colours keep it.
      "after:absolute after:top-full after:right-[calc(-1*var(--gutter))] after:left-0 after:border-line after:border-t-[length:var(--border-w)] after:content-['']",
      !slim && "invisible opacity-0",
    )}
    style:right={`${gutter}px`}
    style:--gutter={`${gutter}px`}
    style:padding-left={`calc(var(--spacing) * 6 + ${gutter}px)`}
  >
    <div class={cn(column, inset)}>
      <span class="text-fg block truncate font-semibold before:content-[attr(data-title)]" data-title={title}></span>
    </div>
  </div>

  <!--
    The padding at the bottom stays on the scrolling element itself: an
    editor's save bar sticks to its edge by cancelling exactly this much.
  -->
  <div bind:this={body} {onscroll} class="h-full overflow-y-auto px-6 pb-6" data-page-body data-slim={slim || undefined}>
    <div class={cn(column, "gap-section flex flex-col pt-6 pb-12")}>
      <!-- What stands under the title belongs to what follows, which comes a step closer. -->
      <header class={cn("flex flex-col", inset, (level || toolbar) && "-mb-2")}>
        <!-- The sentence takes a line of its own; wrapped actions are ordered after it. -->
        <div bind:this={line} class="flex flex-wrap items-center gap-x-4">
          <h1 bind:this={heading} class="text-fg mr-auto text-2xl tracking-(--tracking-title)">{title}</h1>
          {#if actions}
            <div bind:this={buttons} class={cn("flex max-w-full flex-wrap items-center gap-2", wrapped ? "order-2 mt-2" : "ml-auto justify-end")}>
              {@render actions()}
            </div>
          {/if}
          {#if description}
            <div class="order-1 mt-1 basis-full">
              <p class="text-fg-muted max-w-[60ch]">{description}</p>
            </div>
          {/if}
        </div>
        {#if level}<div class="mt-2">{@render level()}</div>{/if}
        {#if toolbar}
          <div class="mt-3 flex flex-wrap items-center gap-3">{@render toolbar()}</div>
        {/if}
      </header>
      {@render children()}
    </div>
  </div>
</div>
