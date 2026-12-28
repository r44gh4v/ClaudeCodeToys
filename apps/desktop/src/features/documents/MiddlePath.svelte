<!--
  A path on one line. Its end, the folder and the file, stays readable and
  what comes before gives way. The whole path is in the hover text and in
  what is read out or copied.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";

  let { path, class: className }: { path: string; class?: string } = $props();

  const cut = $derived.by(() => {
    const breaks = [...path.matchAll(/[\\/]/g)].map((match) => match.index);
    return breaks.at(-2) ?? breaks.at(-1) ?? 0;
  });
</script>

<code class={cn("flex max-w-full min-w-0", className)} title={path}>
  <span class="overflow-hidden text-ellipsis whitespace-pre">{path.slice(0, cut)}</span><span class="max-w-full shrink-0 overflow-hidden text-ellipsis whitespace-pre">{path.slice(cut)}</span>
</code>
