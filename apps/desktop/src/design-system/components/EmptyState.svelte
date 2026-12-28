<script lang="ts">
  import type { Component, Snippet } from "svelte";

  interface Props {
    title: string;
    description?: string;
    icon?: Component<{ class?: string }>;
    /** Buttons under the text. */
    actions?: Snippet;
  }

  let { title, description, icon: IconComponent, actions }: Props = $props();
</script>

<div class="flex flex-col items-center px-6 py-12 text-center">
  {#if IconComponent}
    <div class="text-fg-subtle mb-3 flex"><IconComponent class="size-6" /></div>
  {/if}
  <h3 class="text-fg text-base">{title}</h3>
  {#if description}<p class="text-fg-muted mt-1 max-w-[52ch] text-xs">{description}</p>{/if}
  {#if actions}<div class="mt-4 flex flex-wrap items-center justify-center gap-2">{@render actions()}</div>{/if}
</div>
