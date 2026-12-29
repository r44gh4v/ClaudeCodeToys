<!--
  Something to know about a page as a whole: one quiet line above its lists,
  with a warning dot when something could not be read.
-->
<script lang="ts">
  interface Props {
    text: string;
    warning?: boolean;
  }

  let { text, warning = false }: Props = $props();
</script>

<p class="text-fg-muted px-row-x flex items-start gap-2 text-xs wrap-anywhere" role="status">
  {#if warning}<span class="rounded-pill bg-warning mt-1.5 size-[calc(var(--spacing)*1.75)] shrink-0" aria-hidden="true" data-dot></span>{/if}
  <span class="min-w-0">{text}</span>
</p>
