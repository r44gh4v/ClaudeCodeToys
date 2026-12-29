<!--
  A state that asks nothing of the person: a grey dot and a word. It stands
  under or beside the other states (`Chip`), so that their words line up.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    title?: string;
    /** A second line under the word. */
    sub?: string;
    class?: string;
    children: Snippet;
  }

  let { title, sub, class: className, children }: Props = $props();
</script>

<span class={cn("text-fg-muted inline-flex max-w-full flex-col text-xs whitespace-nowrap", className)} {title}>
  <span class="inline-flex min-h-5 items-center gap-2">
    <span class="rounded-pill bg-fg-subtle size-[calc(var(--spacing)*1.75)] shrink-0" aria-hidden="true" data-dot></span>
    {@render children()}
  </span>
  {#if sub}<span class="text-fg-subtle text-caption mt-0.75 pl-3.75 break-words">{sub}</span>{/if}
</span>
