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

  const tones: Record<Tone, string> = {
    neutral: "bg-hover text-fg-muted",
    brand: "bg-brand-subtle text-brand-fg",
    success: "bg-success-subtle text-success-fg",
    warning: "bg-warning-subtle text-warning-fg",
    danger: "bg-danger-subtle text-danger-fg",
    info: "bg-info-subtle text-info-fg",
  };
</script>

<span
  {title}
  class={cn(
    "rounded-pill inline-flex h-5 max-w-full items-center gap-1 px-2 text-xs font-medium whitespace-nowrap",
    tones[tone],
    mono && "font-mono font-normal",
    className,
  )}
>
  {@render children()}
</span>
