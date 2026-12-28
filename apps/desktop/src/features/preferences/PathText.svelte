<!--
  A path in the typewriter face. A long one breaks between folders, and inside
  a name only when that name alone is wider than the line.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";

  let { path, class: className }: { path: string; class?: string } = $props();

  // Each part keeps the separator that ends it, so the text read or copied is the path as it was.
  const parts = $derived(path.split(/(?<=[\\/])/));
</script>

<code class={cn("wrap-anywhere", className)}>{#each parts as part, index (index)}{part}<wbr />{/each}</code>
