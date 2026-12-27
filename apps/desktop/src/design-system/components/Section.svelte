<script lang="ts">
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";

  interface Props {
    title?: string;
    description?: string;
    /** Shown on the right of the title, such as a count or a button. */
    aside?: Snippet;
    /** Lay children out freely instead of as divided rows on a surface. */
    plain?: boolean;
    class?: string;
    children: Snippet;
  }

  let { title, description, aside, plain = false, class: className, children }: Props = $props();
</script>

<section class={cn("flex flex-col gap-3", className)}>
  {#if title || aside}
    <div class="flex items-end gap-4">
      <div class="min-w-0 flex-1">
        {#if title}<h2 class="text-fg text-lg">{title}</h2>{/if}
        {#if description}<p class="text-fg-muted mt-0.5 max-w-[62ch]">{description}</p>{/if}
      </div>
      {#if aside}<div class="flex shrink-0 items-center gap-2">{@render aside()}</div>{/if}
    </div>
  {/if}
  {#if plain}
    {@render children()}
  {:else}
    <div class="bg-surface rounded-surface divide-line-subtle shadow-raised divide-y border-[length:var(--border-w)]">
      {@render children()}
    </div>
  {/if}
</section>
