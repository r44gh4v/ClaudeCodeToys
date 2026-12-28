<!--
  A command, a path or an address on one line, shortened in the middle where it
  has no room, so that its start and its end both stay in view. The whole text
  is in the page, for a screen reader and for search; show it in full where the
  row opens.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";

  interface Props {
    text: string;
    class?: string;
  }

  let { text, class: className }: Props = $props();

  // Enough of the end to tell two long texts apart.
  const END = 16;
  const line = $derived(text.replace(/\s*\n\s*/g, " "));
  const cut = $derived(line.length > END * 2 ? line.length - END : line.length);
</script>

<code class={cn("flex min-w-0 text-xs", className)} title={line}><span class="overflow-hidden text-ellipsis whitespace-pre">{line.slice(0, cut)}</span><span class="shrink-0 whitespace-pre">{line.slice(cut)}</span></code>
