<!--
  One setting of a profile, with the same controls the Settings page uses.
  What the check says about it is shown with it.
-->
<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { isInline } from "@/components/value/describe";
  import { Button, Chip, Notice, Row, scopeMeta } from "@/design-system";
  import type { JsonValue, ProfileFinding, Severity } from "@/lib/ipc";
  import { type ProfileRow, credentialsAt, editorFor, holdsList, isEmptyGroup, onceEach, organisationOnly } from "./model";

  interface Props {
    row: ProfileRow;
    editable: boolean;
    findings: readonly ProfileFinding[];
    /** A text setting that was just added and has nothing typed in it. */
    unfilled: boolean;
    /** Names this draft and setting, so typed text stays with them. */
    draftKey: string;
    suggestions?: readonly { name: string; description: string }[];
    onchange: (value: JsonValue | undefined) => void;
    onremove: () => void;
  }

  let { row, editable, findings, unfilled, draftKey, suggestions, onchange, onremove }: Props = $props();

  const entry = $derived(row.entry);
  const kind = $derived(editorFor(entry, row.value));
  const inline = $derived(isInline(kind));

  // As on the Settings page, a credential stays hidden until asked for.
  const MASK = "••••••••";
  let revealed = $state(false);
  const credentials = $derived(credentialsAt(findings, row.path));
  const concealed = $derived(!revealed && credentials.length > 0);
  // A map masks its own entries, each with a button to show it.
  const concealEditor = $derived(concealed && (kind !== "string-map" || credentials.includes("")));

  const scopes = $derived(entry?.scopes ?? []);
  const onlySome = $derived(scopes.length > 0 && !(["user", "project", "local"] as const).every((scope) => scopes.includes(scope)));

  const tones: Record<Severity, "info" | "warning" | "danger"> = { info: "info", warning: "warning", danger: "danger" };

  /** Taking the last entry out of a list or a map leaves it in the profile, ready for another. */
  function changeGroup(value: JsonValue | undefined) {
    if (value === undefined && kind === "string-list") onchange([]);
    else if (value === undefined && kind === "string-map") onchange({});
    else onchange(value);
  }
</script>

{#snippet below()}
  <div class="flex flex-col gap-2">
    {#if !inline}
      <div class="bg-sunken rounded-control p-3">
        {#if concealEditor}
          <HiddenCredential shown={MASK} onreveal={() => (revealed = true)} />
        {:else}
          <ComplexValue
            {kind}
            value={row.value}
            label={row.title}
            {draftKey}
            disabled={!editable}
            secretKeys={revealed ? [] : credentials}
            suggestions={editable ? suggestions : undefined}
            onchange={changeGroup}
          />
        {/if}
      </div>
    {/if}
    {#if holdsList(row.value)}
      <p class="text-fg-muted text-xs">Applying the profile adds these to the list in the file. Nothing already there is removed.</p>
    {/if}
    {#if editable && isEmptyGroup(row.value)}
      <p class="text-fg-muted text-xs">Nothing is in it yet, so applying the profile changes nothing here.</p>
    {/if}
    {#if unfilled}
      <p class="text-danger-fg text-xs" role="alert">Type a value, or take this setting out.</p>
    {/if}
    {#each onceEach(findings) as finding (`${finding.code} ${finding.message}`)}
      {#if finding.blocks}
        <p class="text-danger-fg text-xs" role="alert">{finding.message}</p>
      {:else}
        <Notice tone={tones[finding.severity]}>{finding.message}</Notice>
      {/if}
    {/each}
  </div>
{/snippet}

<div role="group" aria-label={row.title} data-setting={row.key}>
  <!-- Descriptions hold long addresses, and this column is narrower than the Settings page. -->
  <Row
    class="break-words"
    title={row.title}
    description={row.description}
    below={!inline || holdsList(row.value) || unfilled || findings.length > 0 ? below : undefined}
  >
    {#snippet meta()}
      <code class="text-fg-subtle text-xs">{row.key}</code>
      {#if organisationOnly(entry)}
        <Chip tone="warning">Only your organisation can set this</Chip>
      {:else if entry?.globalConfig}
        <Chip tone="warning" title="Claude Code keeps this in ~/.claude.json">Has no effect in a settings file</Chip>
      {:else if onlySome}
        <Chip tone="warning" title="Claude Code only honours this key in the files listed">
          Only works in {scopes.map((scope) => scopeMeta[scope].label.toLowerCase()).join(" or ")} settings
        </Chip>
      {/if}
      {#if entry?.deprecated}<Chip tone="warning" title={entry.deprecated}>Deprecated</Chip>{/if}
      {#if entry?.status === "experimental"}<Chip tone="info">Experimental</Chip>{/if}
    {/snippet}

    {#snippet control()}
      {#if inline && concealed}
        <span class="text-fg-muted">{MASK}</span>
        <Button variant="outline" size="sm" aria-label={`Show ${row.title}, including the credential`} onclick={() => (revealed = true)}>Show</Button>
      {:else if inline}
        <InlineValue {kind} spec={entry?.value} value={row.value} label={row.title} disabled={!editable} {onchange} />
      {/if}
      {#if editable}
        <Button variant="ghost" size="icon-sm" aria-label={`Take ${row.title} out of the profile`} title="Take out of the profile" onclick={onremove}>
          <Trash2 />
        </Button>
      {/if}
    {/snippet}
  </Row>
</div>
