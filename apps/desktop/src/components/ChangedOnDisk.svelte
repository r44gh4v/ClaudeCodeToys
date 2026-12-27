<!--
  Shown when a file changed while the user was editing it. Their text is
  kept; they choose which version to go on with before they can save.
-->
<script lang="ts">
  import { Button, Notice } from "@/design-system";

  interface Props {
    /** The content as it is now. */
    current: string;
    onkeep: () => void;
    onreload: () => void;
  }

  let { current, onkeep, onreload }: Props = $props();
  let comparing = $state(false);
</script>

<Notice tone="warning" title="This changed on disk while you were editing">
  Your text is still here. Compare the two, then keep yours or use the new one. Nothing can be saved until you choose.
  {#snippet actions()}
    <Button variant="outline" size="sm" aria-expanded={comparing} onclick={() => (comparing = !comparing)}>
      {comparing ? "Hide the new version" : "Compare"}
    </Button>
    <Button variant="outline" size="sm" onclick={onkeep}>Keep mine</Button>
    <Button variant="outline" size="sm" onclick={onreload}>Use the new version</Button>
  {/snippet}
</Notice>
{#if comparing}
  <pre aria-label="The new version" class="bg-sunken text-fg rounded-control max-h-64 overflow-auto p-3 font-mono text-xs leading-5">{current === "" ? "(empty)" : current}</pre>
{/if}
