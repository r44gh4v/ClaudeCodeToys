<!--
  Something of a card that could not be read, said as one of its rows: what
  happened, a way to try again, and the technical detail on request, under the
  words, so that the row keeps one control. A page that has nothing else to
  show uses `ErrorState`.
-->
<script lang="ts">
  import { Button, Row } from "@/design-system";

  interface Props {
    /** What went wrong, in plain words. */
    title: string;
    /** One more line, when the title does not say it all. */
    message?: string;
    detail?: string | null;
    onretry: () => void;
  }

  let { title, message, detail = null, onretry }: Props = $props();
  const id = $props.id();
  let shown = $state(false);
</script>

{#snippet toggle()}
  <button type="button" class="text-fg-muted inline-flex min-h-6 items-center rounded-xs text-xs underline underline-offset-2" aria-expanded={shown} aria-controls={shown ? id : undefined} onclick={() => (shown = !shown)}>
    Details
  </button>
{/snippet}

{#snippet technical()}
  {#if shown}<pre {id} class="bg-sunken rounded-control overflow-x-auto p-2 text-xs whitespace-pre-wrap wrap-anywhere">{detail}</pre>{/if}
{/snippet}

<div role="alert" class="*:rounded-[inherit]">
  <!-- A row title is not a sentence. -->
  <Row title={title.replace(/\.$/, "")} description={message} mark="danger" meta={detail ? toggle : undefined} below={detail ? technical : undefined}>
    {#snippet control()}<Button variant="outline" onclick={onretry}>Try again</Button>{/snippet}
  </Row>
</div>
