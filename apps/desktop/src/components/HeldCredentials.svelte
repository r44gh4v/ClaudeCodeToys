<!--
  Stands where a file's own text would, when the file holds a credential:
  nothing of the text is drawn until the user asks for it.
-->
<script lang="ts">
  import { Button, Notice } from "@/design-system";

  interface Props {
    /** What the button that shows the file says. */
    action?: string;
    onreveal: () => void;
  }

  let { action = "Show it anyway", onreveal }: Props = $props();
</script>

<Notice tone="warning" title="This file holds credentials">
  It is shown exactly as it is written, so they would be on screen. Check that no one else can see your screen first.
  {#snippet actions()}
    <Button variant="outline" size="sm" onclick={onreveal}>{action}</Button>
  {/snippet}
</Notice>
