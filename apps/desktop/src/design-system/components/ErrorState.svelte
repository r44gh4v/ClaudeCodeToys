<script lang="ts">
  import { Button } from "../vendor/ui/button";
  import Notice from "./Notice.svelte";

  interface Props {
    /** What went wrong, in plain language. */
    message: string;
    /** Technical detail, shown on request. */
    detail?: string | null;
    onretry?: () => void;
  }

  let { message, detail = null, onretry }: Props = $props();
  let showDetail = $state(false);
</script>

<Notice tone="danger" title={message} failed>
  {#snippet actions()}
    {#if onretry}<Button variant="outline" size="sm" onclick={onretry}>Try again</Button>{/if}
  {/snippet}
  {#if detail}
    <button type="button" class="text-fg-muted inline-flex min-h-6 items-center underline underline-offset-2" onclick={() => (showDetail = !showDetail)}>
      {showDetail ? "Hide details" : "Show details"}
    </button>
    {#if showDetail}
      <pre class="bg-sunken rounded-control mt-2 overflow-x-auto p-2 text-xs whitespace-pre-wrap">{detail}</pre>
    {/if}
  {/if}
</Notice>
