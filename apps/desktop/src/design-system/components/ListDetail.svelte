<!--
  A list beside the editor of what is chosen in it (skills, agents,
  instructions, profiles). In a narrow window the two come one after the
  other: the list, then the editor with a way back. Put it on a `Page` with
  `split`.

    <ListDetail chosen={id !== null} backLabel="All profiles" onback={leave}>
      {#snippet list()}...{/snippet}
      {#snippet detail()}...{/snippet}
    </ListDetail>

  - `chosen`: something is open, also a new one that has no name yet.
  - `onback` leaves it. Ask about unsaved text there
    (`drafts.confirmLeave()`) before clearing the choice.
  - Where the window is narrow, choose nothing by yourself: see
    `isSideBySide()`.
  The list stays in the page while hidden, so that the way back returns the
  focus to the entry that was opened.
-->
<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import { type Snippet, tick, untrack } from "svelte";
  import { isSideBySide } from "../split.svelte";
  import { Button } from "../vendor/ui/button";

  interface Props {
    chosen: boolean;
    backLabel: string;
    onback: () => void;
    list: Snippet;
    detail: Snippet;
  }

  let { chosen, backLabel, onback, list, detail }: Props = $props();

  const side = $derived(isSideBySide());

  let listBox = $state<HTMLElement>();
  let back = $state<HTMLElement | null>(null);
  let from: HTMLElement | null = null;

  function remember(event: Event) {
    const entry = (event.target as Element).closest<HTMLElement>("a[href], button, [tabindex]");
    if (entry && listBox?.contains(entry)) from = entry;
  }

  // Only a change of the choice moves the focus, not the window growing or shrinking.
  let before = untrack(() => chosen);
  $effect(() => {
    const now = chosen;
    if (now === before) return;
    before = now;
    if (untrack(() => side)) return;
    void tick().then(() => (now ? back : from?.isConnected ? from : null)?.focus());
  });
</script>

<div class="gap-section flex min-w-0 items-start" data-list-detail={side ? "side" : "stacked"}>
  <!-- Capture: a pointer press does not focus a button in every engine. -->
  <div bind:this={listBox} class={side ? "w-list shrink-0" : "min-w-0 flex-1"} hidden={!side && chosen} onfocusincapture={remember} onclickcapture={remember}>
    {@render list()}
  </div>
  {#if side || chosen}
    <div class="flex min-w-0 flex-1 flex-col gap-3">
      {#if !side}
        <!-- Its arrow stands where the words of the rows below start: the row's inset, less the button's own. -->
        <Button bind:ref={back} variant="ghost" class="ms-[calc(var(--row-x)-var(--spacing)*3.5)] self-start" onclick={onback}><ArrowLeft /> {backLabel}</Button>
      {/if}
      {@render detail()}
    </div>
  {/if}
</div>
