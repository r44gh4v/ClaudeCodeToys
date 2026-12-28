<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import Info from "@lucide/svelte/icons/info";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  type Tone = "info" | "success" | "warning" | "danger";

  interface Props {
    tone?: Tone;
    title?: string;
    /** Stands in for something that could not be shown. Marked in the page, whatever the words are. */
    failed?: boolean;
    /** Buttons on the right. */
    actions?: Snippet;
    class?: string;
    children?: Snippet;
  }

  let { tone = "info", title, failed = false, actions, class: className, children }: Props = $props();

  // Something to know sits on a plain card; something to look at is tinted as well.
  const styles: Record<Tone, { box: string; icon: string }> = {
    info: { box: "bg-surface shadow-control", icon: "text-info" },
    success: { box: "bg-surface shadow-control", icon: "text-success" },
    warning: { box: "bg-warning-subtle", icon: "text-warning-fg" },
    danger: { box: "bg-danger-subtle", icon: "text-danger" },
  };
  const icons = { info: Info, success: CircleCheck, warning: TriangleAlert, danger: CircleAlert };
  const IconComponent = $derived(icons[tone]);
</script>

<div
  role={tone === "danger" || tone === "warning" ? "alert" : "status"}
  data-failed={failed || undefined}
  class={cn("rounded-surface flex items-start gap-3 border-[length:var(--border-w)] px-4 py-3", styles[tone].box, className)}
>
  <IconComponent class={cn("mt-[calc((var(--type-sm-line)-var(--size-icon))/2)] size-icon shrink-0", styles[tone].icon)} aria-hidden="true" />
  <!-- Where the buttons leave the words too little room, they move under them. -->
  <div class="flex min-w-0 flex-1 flex-wrap items-center gap-x-4 gap-y-2">
    <div class="text-fg min-w-0 flex-1 basis-64 break-words">
      {#if title}<div class="font-medium">{title}</div>{/if}
      {#if children}<div class={cn("text-fg-muted", title && "mt-0.5 text-xs")}>{@render children()}</div>{/if}
    </div>
    {#if actions}<div class="flex flex-wrap items-center gap-2">{@render actions()}</div>{/if}
  </div>
</div>
