<!--
  A command, a path or an address on one line, shortened in the middle where it
  has no room, so that its start and its end both stay in view. The whole text
  stays in the page, for a screen reader and for search, and is what copying
  across the cut gives; show it in full where the row opens.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";
  import { shortened } from "./shorten";

  interface Props {
    text: string;
    class?: string;
  }

  let { text, class: className }: Props = $props();

  const line = $derived(text.replace(/\s*\n\s*/g, " "));
  // The text is set in mono, so what fits is a number of characters.
  const SAMPLE = "0".repeat(40);
  let width = $state(0);
  let sample = $state(0);
  const fits = $derived(sample > 0 ? Math.floor((width * SAMPLE.length) / sample) : 0);
  const cut = $derived(shortened(line, fits));

  // A selection across the cut would copy the "…" with it, so the whole line is
  // given instead. A part of one end, or a selection that runs on into other
  // text, is copied as it is.
  function copyWhole(event: ClipboardEvent) {
    const selection = getSelection();
    if (cut === line || !selection?.rangeCount) return;
    const selected = selection.getRangeAt(0);
    const own = document.createRange();
    own.selectNodeContents(event.currentTarget as Node);
    if (selected.compareBoundaryPoints(Range.START_TO_START, own) > 0) own.setStart(selected.startContainer, selected.startOffset);
    if (selected.compareBoundaryPoints(Range.END_TO_END, own) < 0) own.setEnd(selected.endContainer, selected.endOffset);
    // Selecting a whole line can end just past it, with no text of another.
    if (!own.toString().includes("…") || own.toString().trim() !== selected.toString().trim()) return;
    event.clipboardData?.setData("text/plain", line);
    event.preventDefault();
  }
</script>

<code class={cn("relative block min-w-0 overflow-hidden text-xs whitespace-pre", className)} title={line} bind:clientWidth={width} oncopy={copyWhole}
  ><span class="invisible absolute" aria-hidden="true" bind:offsetWidth={sample}>{SAMPLE}</span>{#if cut === line}{line}{:else}<span class="sr-only">{line}</span><span aria-hidden="true">{cut}</span>{/if}</code
>
