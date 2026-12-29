<!--
  Words from the backend that mark technical names with backquotes, such as
  "The allow rule `Bash` is very broad". The names are set in mono and the
  backquotes are not shown.

    <CodeText text={finding.title} />

  A backquote with no partner is left as it is, so that nothing is lost.
-->
<script lang="ts">
  interface Props {
    text: string;
  }

  let { text }: Props = $props();

  // Splitting around pairs puts the names at the odd places.
  const parts = $derived(text.split(/`([^`]+)`/));
</script>

{#each parts as part, index (index)}{#if index % 2 === 1}<code class="wrap-anywhere">{part}</code>{:else}{part}{/if}{/each}
