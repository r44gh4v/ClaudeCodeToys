<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    title?: string;
    /** How many things the section holds, shown beside the title. */
    count?: number;
    description?: string;
    /** Shown on the right of the title, such as a count or a button. */
    aside?: Snippet;
    /** Between the title and the card, such as a search box for its rows. */
    toolbar?: Snippet;
    /** Lay children out freely instead of as divided rows on a surface. */
    plain?: boolean;
    class?: string;
    children: Snippet;
  }

  let { title, count, description, aside, toolbar, plain = false, class: className, children }: Props = $props();
</script>

<section class={cn("flex flex-col gap-3", className)}>
  {#if title || aside}
    <div class="px-row-x flex items-end gap-4">
      <div class="min-w-0 flex-1">
        {#if title}
          <h2 class="text-fg text-lg">
            {title} {#if count !== undefined}<span class="text-fg-subtle ml-1 text-base font-normal tracking-normal tabular-nums">{count}</span>{/if}
          </h2>
        {/if}
        {#if description}<p class="text-fg-muted mt-0.5 max-w-[68ch] text-xs">{description}</p>{/if}
      </div>
      {#if aside}<div class="flex shrink-0 items-center gap-2">{@render aside()}</div>{/if}
    </div>
  {/if}
  {@render toolbar?.()}
  {#if plain}
    {@render children()}
  {:else}
    <!-- states.css draws the hairline between rows, inset from the card's edges. -->
    <div class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" data-rows>
      {@render children()}
    </div>
  {/if}
</section>
