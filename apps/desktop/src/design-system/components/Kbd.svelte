<script lang="ts">
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<kbd
  class="bg-sunken text-fg-subtle rounded-xs text-caption inline-flex h-[calc(var(--spacing)*5.5)] min-w-[calc(var(--spacing)*5.5)] items-center justify-center border-[length:var(--border-w)] px-1.25 font-sans font-medium"
>
  {@render children()}
</kbd>
