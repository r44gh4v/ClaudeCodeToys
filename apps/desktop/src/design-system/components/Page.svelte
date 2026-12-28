<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    title: string;
    /** One or two sentences under the title. */
    description?: string;
    /** Controls on the right of the header. */
    actions?: Snippet;
    /** Controls under the header, such as scope tabs or filters. */
    toolbar?: Snippet;
    /** Use the full width instead of the reading width. */
    wide?: boolean;
    children: Snippet;
  }

  let { title, description, actions, toolbar, wide = false, children }: Props = $props();

  let body = $state<HTMLElement>();
  let heading = $state<HTMLElement>();
  let bar = $state<HTMLElement>();
  /** True once the title has scrolled away, when the slim bar takes its place. */
  let slim = $state(false);
  /** Room the scrollbar takes on each side, which the slim bar leaves free. */
  let gutter = $state(0);

  function onscroll() {
    if (!body || !heading || !bar) return;
    gutter = (body.offsetWidth - body.clientWidth) / 2;
    slim = body.scrollTop > 0 && heading.getBoundingClientRect().bottom <= bar.getBoundingClientRect().bottom;
  }

  // The reading width, centred. A card's rows are inset by the row padding, and the title lines up with them.
  const column = $derived(cn("mx-auto w-full", !wide && "max-w-column"));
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
      <header class={cn("flex flex-col", inset)}>
        <!-- With too little room the actions go below the title, so that the title is never broken. -->
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <h1 bind:this={heading} class="text-fg mr-auto text-2xl">{title}</h1>
          {#if actions}
            <div class="ml-auto flex flex-wrap items-center justify-end gap-2">{@render actions()}</div>
          {/if}
        </div>
        {#if description}
          <p class="text-fg-muted mt-1 max-w-[60ch]">{description}</p>
        {/if}
        {#if toolbar}
          <div class="mt-3 flex flex-wrap items-center gap-3">{@render toolbar()}</div>
        {/if}
      </header>
      {@render children()}
    </div>
  </div>
</div>
