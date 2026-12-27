<script lang="ts">
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<kbd
  class="bg-sunken text-fg-muted border-line inline-flex h-5 min-w-5 items-center justify-center rounded-xs border px-1 font-mono text-xs"
>
  {@render children()}
</kbd>
