<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    title: string;
    /** One or two sentences under the title. */
    description?: string;
    /** Controls on the right of the header. */
    actions?: Snippet;
    /** Controls under the header, such as scope tabs or filters. */
    toolbar?: Snippet;
    /** Use the full width instead of the reading width. */
    wide?: boolean;
    children: Snippet;
  }

  let { title, description, actions, toolbar, wide = false, children }: Props = $props();
</script>

<!-- In a short window, as at 200% zoom, the header scrolls away with the rest instead of taking the room. -->
<div class="flex h-full min-h-0 flex-col [@media(max-height:32rem)]:overflow-y-auto">
  <header class="border-line-subtle shrink-0 border-b px-8 pt-6 pb-4">
    <div class={cn("mx-auto flex w-full flex-wrap items-start gap-x-6 gap-y-3", !wide && "max-w-[var(--layout-content-max)]")}>
      <div class="min-w-60 flex-1">
        <h1 class="text-fg text-2xl">{title}</h1>
        {#if description}
          <p class="text-fg-muted mt-1 max-w-[62ch]">{description}</p>
        {/if}
      </div>
      {#if actions}
        <div class="flex flex-wrap items-center gap-2 pt-0.5">{@render actions()}</div>
      {/if}
    </div>
    {#if toolbar}
      <div class={cn("mx-auto mt-4 flex w-full flex-wrap items-center gap-3", !wide && "max-w-[var(--layout-content-max)]")}>
        {@render toolbar()}
      </div>
    {/if}
  </header>
  <div class="min-h-0 flex-1 overflow-y-auto px-8 py-6 [@media(max-height:32rem)]:flex-none [@media(max-height:32rem)]:overflow-visible" data-page-body>
    <div class={cn("mx-auto flex w-full flex-col gap-8", !wide && "max-w-[var(--layout-content-max)]")}>
      {@render children()}
    </div>
  </div>
</div>
