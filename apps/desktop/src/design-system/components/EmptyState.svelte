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
    <div class="bg-sunken text-fg-subtle rounded-surface mb-4 flex size-11 items-center justify-center">
      <IconComponent class="size-5" />
    </div>
  {/if}
  <h3 class="text-fg text-base">{title}</h3>
  {#if description}<p class="text-fg-muted mt-1 max-w-[46ch]">{description}</p>{/if}
  {#if actions}<div class="mt-4 flex items-center gap-2">{@render actions()}</div>{/if}
</div>
