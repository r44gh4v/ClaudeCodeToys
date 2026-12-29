<!--
  A command, a path or an address on one line, shortened in the middle where it
  has no room, so that its start and its end both stay in view. The whole text
  stays in the page, for a screen reader and for search, and is what copying it
  gives; show it in full where the row opens.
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

  // A selection of the line as drawn would copy the "…" with it.
  function copyWhole(event: ClipboardEvent) {
    if (cut === line) return;
    event.clipboardData?.setData("text/plain", line);
    event.preventDefault();
  }
</script>

<code class={cn("relative block min-w-0 overflow-hidden text-xs whitespace-pre", className)} title={line} bind:clientWidth={width} oncopy={copyWhole}
  ><span class="invisible absolute" aria-hidden="true" bind:offsetWidth={sample}>{SAMPLE}</span>{#if cut === line}{line}{:else}<span class="sr-only">{line}</span><span aria-hidden="true">{cut}</span>{/if}</code
>
