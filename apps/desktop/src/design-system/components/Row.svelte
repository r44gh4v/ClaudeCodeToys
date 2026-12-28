<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    title: string;
    description?: string;
    /** Small leading element, such as an icon or the scope stack. */
    leading?: Snippet;
    /** Line under the description for key paths, chips and origin. */
    meta?: Snippet;
    /** The control, right-aligned. */
    control?: Snippet;
    /** Content under the row, such as an inline editor or a warning. */
    below?: Snippet;
    /** Dim the text: the value is not in effect. */
    muted?: boolean;
    class?: string;
  }

  let { title, description, leading, meta, control, below, muted = false, class: className }: Props = $props();
</script>

<div class={cn("px-4 py-3", className)}>
  <!-- The control moves underneath when there is not room for both. -->
  <div class="flex flex-wrap items-start gap-3">
    {#if leading}<div class="flex shrink-0 pt-0.5">{@render leading()}</div>{/if}
    <!-- A muted row is quieter through its text colours, never through opacity: fading text takes it below readable contrast. -->
    <div class="min-w-40 flex-1 break-words">
      <div class={cn("font-medium", muted ? "text-fg-muted" : "text-fg")}>{title}</div>
      {#if description}<p class={cn("mt-0.5 max-w-[60ch]", muted ? "text-fg-subtle" : "text-fg-muted")}>{description}</p>{/if}
      {#if meta}<div class="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1">{@render meta()}</div>{/if}
    </div>
    {#if control}<div class="ml-auto flex max-w-[55%] shrink-0 items-center justify-end gap-2">{@render control()}</div>{/if}
  </div>
  {#if below}<div class="mt-3">{@render below()}</div>{/if}
</div>
