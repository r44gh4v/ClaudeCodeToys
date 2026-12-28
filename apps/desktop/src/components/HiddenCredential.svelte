<!--
  Stands where a text box would, when the stored text holds a credential:
  the text with it masked, and a button for seeing and changing it.
-->
<script lang="ts">
  import { Button, Notice } from "@/design-system";

  interface Props {
    /** The stored text with its credentials masked. */
    shown: string;
    onreveal: () => void;
  }

  let { shown, onreveal }: Props = $props();
</script>

<Notice tone="info" title="Hidden, because it holds a credential">
  <code class="text-fg block text-xs break-all whitespace-pre-wrap" data-testid="hidden-credential">{shown}</code>
  <!-- The notice quiets its body text, which a button on its tint cannot afford. -->
  <Button type="button" variant="outline" size="sm" class="text-fg mt-2" onclick={onreveal}>Show and edit, including the credential</Button>
</Notice>
