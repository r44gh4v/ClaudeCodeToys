<!--
  A page that could not read its files or facts: what happened in plain words,
  the technical message small below it, and another try.
-->
<script lang="ts">
  import { Button, Notice } from "@/design-system";

  interface Props {
    title: string;
    error: { message: string; detail?: string | null };
    onretry: () => void;
  }

  let { title, error, onretry }: Props = $props();
</script>

<Notice tone="danger" {title} failed>
  {#snippet actions()}
    <Button variant="outline" size="sm" onclick={onretry}>Try again</Button>
  {/snippet}
  <p class="text-fg-muted text-xs wrap-anywhere">{error.message}{error.detail ? ` ${error.detail}` : ""}</p>
</Notice>
