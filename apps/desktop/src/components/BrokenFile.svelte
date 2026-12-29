<!--
  What a page of one level shows in place of its lists and values when that
  level's settings file cannot be read: nothing about it is known, so nothing
  such as "Nothing is blocked" may be said.
-->
<script lang="ts">
  import { Notice, Section } from "@/design-system";

  /** The file is the organisation's, which the person cannot mend. */
  let { managed = false }: { managed?: boolean } = $props();
</script>

<Notice tone="danger" title={managed ? "Your organisation's settings file is not valid JSON" : "This settings file is not valid JSON"}>
  {managed ? "Only your organisation can correct it." : 'To correct it, open Claude settings, then "..." and "Edit as text".'}
</Notice>
<Section>
  <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">Not known until the file is fixed.</p>
</Section>
