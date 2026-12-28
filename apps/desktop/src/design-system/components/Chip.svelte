<!--
  A state as a dot and a word, or a plain fact as a quiet word. This is the
  one way a state is shown, in a row or anywhere else.

    <Chip tone="success">Connected</Chip>
    <Chip tone="danger" sub="Last tried 5 minutes ago">Does not answer</Chip>
    <Chip busy>Checking</Chip>
    <Chip>Derived</Chip>            a fact: no dot, muted
    <Chip mono>v1.2.3</Chip>

  `sub` is a second line under the word. `busy` turns the dot into a spinner.
  A state that appears after the person did something belongs in a live
  region, which the page provides.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  type Tone = "neutral" | "brand" | "success" | "warning" | "danger" | "info";

  interface Props {
    tone?: Tone;
    /** Monospace text, for keys, paths and versions. */
    mono?: boolean;
    title?: string;
    /** A second line under the word, such as when it was last looked at. */
    sub?: string;
    /** Something is being found out: a spinner stands where the dot would. */
    busy?: boolean;
    class?: string;
    children: Snippet;
  }

  let { tone = "neutral", mono = false, title, sub, busy = false, class: className, children }: Props = $props();

  // A state is a dot and a word. A plain fact is the word alone, quietly.
  const tones: Record<Tone, { text: string; dot: string | null }> = {
    neutral: { text: "text-fg-muted", dot: null },
    brand: { text: "text-brand-fg", dot: "bg-brand" },
    success: { text: "text-success-fg", dot: "bg-success" },
    warning: { text: "text-warning-fg", dot: "bg-warning" },
    danger: { text: "text-danger-fg", dot: "bg-danger" },
    info: { text: "text-info-fg", dot: "bg-info" },
  };
</script>

{#snippet line()}
  {#if busy}
    <span class="rounded-pill border-line-strong border-t-fg-muted size-[calc(var(--spacing)*2.75)] shrink-0 animate-spin border-[length:calc(var(--border-w)*1.5)]" aria-hidden="true" data-spinner></span>
  {:else if tones[tone].dot}
    <span class={cn("rounded-pill size-[calc(var(--spacing)*1.75)] shrink-0", tones[tone].dot)} aria-hidden="true" data-dot></span>
  {/if}
  {@render children()}
{/snippet}

{#if sub}
  <span {title} class={cn("inline-flex max-w-full flex-col text-xs", tones[tone].text, className)}>
    <span class={cn("inline-flex items-center gap-2 whitespace-nowrap", mono && "font-mono")}>{@render line()}</span>
    <!-- Under the word, past the room of the dot. -->
    <span class={cn("text-fg-subtle text-caption mt-0.75 break-words", (busy || tones[tone].dot) && "pl-3.75")}>{sub}</span>
  </span>
{:else}
  <span {title} class={cn("inline-flex min-h-5 max-w-full items-center gap-2 text-xs whitespace-nowrap", tones[tone].text, mono && "font-mono", className)}>
    {@render line()}
  </span>
{/if}
