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

  const styles: Record<Tone, { box: string; icon: string }> = {
    info: { box: "bg-info-subtle", icon: "text-info" },
    success: { box: "bg-success-subtle", icon: "text-success" },
    warning: { box: "bg-warning-subtle", icon: "text-warning-fg" },
    danger: { box: "bg-danger-subtle", icon: "text-danger" },
  };
  const icons = { info: Info, success: CircleCheck, warning: TriangleAlert, danger: CircleAlert };
  const IconComponent = $derived(icons[tone]);
</script>

<div
  role={tone === "danger" || tone === "warning" ? "alert" : "status"}
  data-failed={failed || undefined}
  class={cn("rounded-control flex flex-wrap items-start gap-3 px-3.5 py-3", styles[tone].box, className)}
>
  <IconComponent class={cn("mt-0.5 size-4 shrink-0", styles[tone].icon)} aria-hidden="true" />
  <!-- Wide enough to read; the buttons move underneath when there is not room for both. -->
  <div class="text-fg min-w-48 flex-1 break-words">
    {#if title}<div class="font-medium">{title}</div>{/if}
    {#if children}<div class={cn("text-fg-muted", title && "mt-0.5")}>{@render children()}</div>{/if}
  </div>
  {#if actions}<div class="flex shrink-0 items-center gap-2">{@render actions()}</div>{/if}
</div>
