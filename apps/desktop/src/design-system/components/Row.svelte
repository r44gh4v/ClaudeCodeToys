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
    /** The control, right-aligned. A switch here says On or Off beside it. */
    control?: Snippet;
    /** Details under the row, such as an inline editor or a warning, below a hairline. */
    below?: Snippet;
    /** Dim the text: the value is not in effect. */
    muted?: boolean;
    class?: string;
  }

  let { title, description, leading, meta, control, below, muted = false, class: className }: Props = $props();
</script>

<div class={cn("min-h-row px-row-x py-row-y flex flex-col justify-center", className)} data-row>
  <!-- Where there is no room beside the text, the control moves under it. -->
  <div class="flex flex-wrap items-center gap-x-8 gap-y-3">
    <div class="flex min-w-0 flex-1 basis-60 gap-3">
      {#if leading}<div class="flex shrink-0 pt-0.5">{@render leading()}</div>{/if}
      <!-- A muted row is quieter through its text colours, never through opacity: fading text takes it below readable contrast. -->
      <div class="min-w-0 flex-1 break-words">
        <div class={cn("font-medium", muted ? "text-fg-muted" : "text-fg")}>{title}</div>
        {#if description}<p class={cn("mt-0.75 max-w-[68ch] text-xs", muted ? "text-fg-subtle" : "text-fg-muted")}>{description}</p>{/if}
        {#if meta}<div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1">{@render meta()}</div>{/if}
      </div>
    </div>
    {#if control}<div class="ml-auto flex max-w-full flex-wrap items-center justify-end gap-2 sm:max-w-[55%]" data-row-control>{@render control()}</div>{/if}
  </div>
  <!-- A snippet that draws nothing leaves no hairline and no room behind. -->
  {#if below}<div class="border-line-subtle not-has-[*]:hidden mt-3 border-t-[length:var(--border-w)] pt-3">{@render below()}</div>{/if}
</div>
