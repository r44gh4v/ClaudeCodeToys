<!--
  Something of a card that could not be read, said as one of its rows: what
  happened, a way to try again, and the technical detail on request. A page
  that has nothing else to show uses `ErrorState`.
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
</script>

{#snippet technical()}<pre class="bg-sunken rounded-control overflow-x-auto p-2 text-xs whitespace-pre-wrap">{detail}</pre>{/snippet}

<div role="alert" class="*:rounded-[inherit]">
  <!-- A row title is not a sentence. -->
  <Row title={title.replace(/\.$/, "")} description={message} mark="danger" details={detail ? technical : undefined}>
    {#snippet control()}<Button variant="outline" onclick={onretry}>Try again</Button>{/snippet}
  </Row>
</div>
