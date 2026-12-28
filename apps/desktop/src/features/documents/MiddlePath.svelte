<!--
  A path on one line. Its end, the folder and the file, stays readable and
  what comes before gives way. The whole path is in the hover text and in
  what is read out or copied. It takes the whole width it is given.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";

  let { path, class: className }: { path: string; class?: string } = $props();

  const cut = $derived.by(() => {
    const breaks = [...path.matchAll(/[\\/]/g)].map((match) => match.index);
    return breaks.at(-2) ?? breaks.at(-1) ?? 0;
  });
</script>

<!--
  The room before the end is rounded down to whole characters of this
  monospace face, so that no gap is left between the "..." and the end.
-->
<code class={cn("@container flex w-full min-w-0", className)} title={path}>
  <span class="max-w-[round(down,100cqi_-_var(--tail),1ch)] overflow-hidden text-ellipsis whitespace-pre" style:--tail="{path.length - cut}ch">{path.slice(0, cut)}</span><span class="max-w-full shrink-0 overflow-hidden text-ellipsis whitespace-pre">{path.slice(cut)}</span>
</code>
