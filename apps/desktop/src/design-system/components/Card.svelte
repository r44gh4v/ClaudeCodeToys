<!--
  The outlined card for content that is not rows, such as a form. Its words
  start where the words of a row do. Rows belong in a Section instead, whose
  card has the same edge.

    <Section title="Add a rule" plain><Card><form ...></Card></Section>
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    class?: string;
    children: Snippet;
  }

  let { class: className, children }: Props = $props();
</script>

<div class={cn("bg-surface rounded-surface shadow-control px-row-x py-row-y min-w-0 border-[length:var(--border-w)] wrap-break-word", className)} data-card>
  {@render children()}
</div>
