<!--
  A longer description from a source, quieter than the row's own words, with
  the names in it set in mono: variables, file names, dotted setting names and
  whatever stands between backquotes, which are not shown.
-->
<script lang="ts">
  let { text }: { text: string } = $props();

  // A web address comes first, so that no part of one is taken for a name.
  const NAMES = /(https?:\/\/\S+|`[^`]+`|\b[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+\b|\b[\w-]+\.json\b|\b[a-z]\w*\.[a-z]+[A-Z]\w*\b)/;
  // Splitting around a group puts what it matched at the odd places.
  const parts = $derived(text.split(NAMES));
</script>

<p class="text-fg-muted max-w-[68ch] text-xs wrap-break-word">
  {#each parts as part, index (index)}{#if index % 2 === 1 && !part.startsWith("http")}<code class="wrap-anywhere">{part.replace(/`/g, "")}</code>{:else}{part}{/if}{/each}
</p>
