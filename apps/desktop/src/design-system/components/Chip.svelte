<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  type Tone = "neutral" | "brand" | "success" | "warning" | "danger" | "info";

  interface Props {
    tone?: Tone;
    /** Monospace text, for keys, paths and versions. */
    mono?: boolean;
    title?: string;
    class?: string;
    children: Snippet;
  }

  let { tone = "neutral", mono = false, title, class: className, children }: Props = $props();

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

<span {title} class={cn("inline-flex min-h-5 max-w-full items-center gap-1.5 text-xs whitespace-nowrap", tones[tone].text, mono && "font-mono", className)}>
  {#if tones[tone].dot}<span class={cn("rounded-pill size-[calc(var(--spacing)*1.75)] shrink-0", tones[tone].dot)} aria-hidden="true" data-dot></span>{/if}
  {@render children()}
</span>
