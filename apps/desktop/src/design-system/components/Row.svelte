<!--
  One thing in a card: its name, one line below it, its state, one control,
  and at the end a "..." menu or the arrow that opens its details. Rows stand
  in a Section, which draws the card and the hairlines.

    <Row title="Model" description="The model used unless you choose another.">
      {#snippet titleAside()}Changed{/snippet}
      {#snippet control()}<Select ... />{/snippet}
      {#snippet details()}<DetailList compact>...</DetailList>{/snippet}
    </Row>

  - `code`: a second line in mono, such as a rule, a key or a command.
  - `status`: a `Chip` in a column of its own, so that states line up.
  - `control`: at most one visible action or value; the rest goes in `menu`.
  - `menu`: a `RowMenu`.
  - `details`: opens under the row. The title becomes a button that says
    whether it is open, the arrow is for the pointer only, and the words open
    it too. `bind:open`, or pass `open` and `onopenchange`.
  - `below`: always shown under the row, such as an editor or a warning. With
    `joined` it belongs to the name above it, and no line parts the two.
  - `mark`: a dot in the margin for a row that needs a look. It is read out as
    a word before the title.
  - `backquoted`: the title and description come from the backend, which puts
    technical names between backquotes (see `CodeText`).
  - `href`: the whole row is one link with an arrow. Give it no control, menu
    or details: a link holds nothing else to press. `current` marks the one
    whose editor is open beside a list (`ListDetail`).
  Rows of one card keep one right edge, with or without an arrow (states.css).
-->
<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";
  import CodeText from "./CodeText.svelte";

  interface Props {
    title: string;
    description?: string;
    code?: string;
    mark?: "warning" | "danger" | "info";
    backquoted?: boolean;
    /** Small leading element, such as an icon or the scope stack. */
    leading?: Snippet;
    /** A quiet word beside the title, such as "Changed". */
    titleAside?: Snippet;
    /** Line under the description for key paths, chips and origin. */
    meta?: Snippet;
    status?: Snippet;
    /** The control, right-aligned. A switch here says On or Off beside it. */
    control?: Snippet;
    menu?: Snippet;
    details?: Snippet;
    open?: boolean;
    onopenchange?: (open: boolean) => void;
    href?: string;
    current?: boolean;
    below?: Snippet;
    joined?: boolean;
    /** The title is a technical name. */
    mono?: boolean;
    /** Dim the text: the value is not in effect. */
    muted?: boolean;
    class?: string;
  }

  let {
    title,
    description,
    code,
    mark,
    backquoted = false,
    leading,
    titleAside,
    meta,
    status,
    control,
    menu,
    details,
    open = $bindable(false),
    onopenchange,
    href,
    current = false,
    below,
    joined = false,
    mono = false,
    muted = false,
    class: className,
  }: Props = $props();

  const id = $props.id();
  const ended = $derived(menu !== undefined || details !== undefined || href !== undefined);

  function toggle() {
    open = !open;
    onopenchange?.(open);
  }

  // The words open the details too. Not when something in them was pressed,
  // or when the press was the end of selecting text to copy.
  function pressed(event: MouseEvent) {
    if (!details || (event.target as Element).closest("a, button, input, select, textarea, label") || String(getSelection())) return;
    toggle();
  }

  const frame = $derived(
    cn("min-h-row px-row-x py-row-y grid content-center items-center", ended ? "grid-cols-[minmax(0,1fr)_auto] gap-x-2" : "grid-cols-[minmax(0,1fr)]", className),
  );
  const titleTone = $derived(muted ? "text-fg-muted" : "text-fg");
  const marks = {
    warning: { word: "Warning:", dot: "bg-warning" },
    danger: { word: "Problem:", dot: "bg-danger" },
    info: { word: "Note:", dot: "bg-info" },
  };
</script>

{#snippet text(value: string)}{#if backquoted}<CodeText text={value} />{:else}{value}{/if}{/snippet}

{#snippet words()}
  {#if leading}<span class="flex shrink-0 pt-0.5">{@render leading()}</span>{/if}
  <!-- A muted row is quieter through its text colours, never through opacity: fading text takes it below readable contrast. -->
  <span class="block min-w-0 flex-1 wrap-anywhere">
    <span class={cn("relative flex flex-wrap items-baseline gap-x-2 font-medium", titleTone, mono && "font-mono")}>
      {#if mark}
        <!-- In the margin, so that marked and unmarked rows keep one left edge. -->
        <span class={cn("rounded-pill absolute -start-3.5 top-[calc(0.5lh-var(--spacing)*0.75)] size-1.5", marks[mark].dot)} aria-hidden="true" data-dot></span>
        <span class="sr-only">{marks[mark].word}</span>
      {/if}
      {#if details}
        <button type="button" data-row-title class="-my-px inline-flex min-h-6 items-center rounded-xs text-left font-medium" aria-expanded={open} aria-controls={open ? id : undefined} onclick={toggle}>{@render text(title)}</button>
      {:else}
        <span data-row-title>{@render text(title)}</span>
      {/if}
      {#if titleAside}<span class="text-fg-subtle text-caption font-sans font-normal whitespace-nowrap">{@render titleAside()}</span>{/if}
    </span>
    {#if description}<span class={cn("mt-0.75 block max-w-[68ch] text-xs text-pretty", muted ? "text-fg-subtle" : "text-fg-muted")}>{@render text(description)}</span>{/if}
    {#if code}<code class="text-fg-subtle mt-0.75 block text-xs">{code}</code>{/if}
    {#if meta}<span class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1">{@render meta()}</span>{/if}
  </span>
{/snippet}

{#snippet main()}
  <!-- Where there is no room beside the text, the state and the control move under it. In a
       narrow window, as at 200% zoom, they always do, and start at the edge of the words. -->
  <div class={cn("flex min-w-0 flex-wrap items-center gap-y-3", status ? "gap-x-4" : "gap-x-8")}>
    <!-- The keyboard way is the button that the title is. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="flex min-w-0 flex-1 basis-60 gap-3 max-[44rem]:basis-full" data-row-text data-opens={details ? "" : undefined} onclick={pressed}>{@render words()}</div>
    {#if status}<div class="w-state flex max-w-full shrink-0" data-row-state>{@render status()}</div>{/if}
    {#if control}
      <div class={cn("ml-auto flex max-w-full flex-wrap items-center justify-end gap-2 max-[44rem]:ml-0 max-[44rem]:justify-start min-[44rem]:max-w-[55%]", status && "min-w-39")} data-row-control>{@render control()}</div>
    {:else if status}
      <!-- The room of a control, so that the states of one card stand under each other. -->
      <div class="hidden min-w-39 min-[44rem]:block" aria-hidden="true"></div>
    {/if}
  </div>
{/snippet}

{#snippet arrow()}
  <ChevronRight class={cn("size-icon transition-transform", open && "rotate-90")} aria-hidden="true" />
{/snippet}

{#if href}
  <a {href} class={cn(frame, "text-fg no-underline", current && "bg-selected")} aria-current={current ? "true" : undefined} data-row>
    {@render main()}
    <span class="text-fg-icon size-control-sm -mr-1.75 flex items-center justify-center max-[44rem]:self-start" data-row-end>{@render arrow()}</span>
  </a>
{:else}
  <div class={frame} data-row data-open={details && open ? "" : undefined}>
    {@render main()}
    {#if ended}
      <div class="-mr-1.75 flex items-center gap-1 max-[44rem]:self-start" data-row-end>
        {@render menu?.()}
        {#if details}
          <!-- For the pointer. It takes no focus and says nothing: the title does both. -->
          <span
            class="text-fg-icon hover:bg-hover hover:text-fg size-control-sm flex items-center justify-center rounded-sm"
            aria-hidden="true"
            data-row-arrow
            onmousedown={(event) => event.preventDefault()}
            onclick={toggle}>{@render arrow()}</span
          >
        {/if}
      </div>
    {/if}
    {#if details && open}
      <div {id} class="border-line-subtle animate-in fade-in-0 slide-in-from-top-1 @container/details col-span-full mt-3 border-t-[length:var(--border-w)] pt-3 duration-150" data-row-details>
        {@render details()}
      </div>
    {/if}
    <!-- A snippet that draws nothing leaves no hairline and no room behind. -->
    {#if below}
      <div class={cn("not-has-[*]:hidden col-span-full", joined ? "mt-2" : "border-line-subtle mt-3 border-t-[length:var(--border-w)] pt-3")} data-row-below>{@render below()}</div>
    {/if}
  </div>
{/if}
