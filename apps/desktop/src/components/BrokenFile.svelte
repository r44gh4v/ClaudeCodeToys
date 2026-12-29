<!--
  Settings files that cannot be read: each is named, with the way to it. A page
  of one level shows this in place of its lists and values, since nothing about
  that level is known and nothing such as "Nothing is blocked" may be said.
-->
<script lang="ts">
  import { Button, Notice, Section } from "@/design-system";
  import type { SettingsLayerInfo } from "@/lib/ipc";

  interface Props {
    /** The files that cannot be read. With none, nothing is shown. */
    files: readonly SettingsLayerInfo[];
    /** The page shows one level and leaves out what it would have held. */
    unknown?: boolean;
    /** Off where the file is already on screen as text. */
    link?: boolean;
  }

  let { files, unknown = false, link = true }: Props = $props();

  /** Claude settings, with that level's file shown as text. */
  const asText = (scope: SettingsLayerInfo["scope"]) => `#/settings?${new URLSearchParams(scope === "user" ? { view: "raw" } : { scope, view: "raw" })}`;
</script>

{#each files as item (item.file.path)}
  {const managed = $derived(item.scope === "managed")}
  {const at = $derived(item.parseProblem?.line ? `, line ${item.parseProblem.line}: ${item.parseProblem.message}` : "")}
  <Notice tone="danger" title={managed ? "Your organisation's settings file is not valid JSON" : "This settings file is not valid JSON"}>
    <code class="wrap-anywhere">{item.file.path}</code>{at}. {managed ? "Only your organisation can correct it." : "Claude Code ignores the file until it is fixed."}
    {#snippet actions()}
      {#if link}<Button variant="outline" size="sm" href={asText(item.scope)}>{managed ? "View as text" : "Fix it as text"}</Button>{/if}
    {/snippet}
  </Notice>
{/each}
{#if unknown && files.length > 0}
  <Section>
    <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">Not known until the file is fixed.</p>
  </Section>
{/if}
