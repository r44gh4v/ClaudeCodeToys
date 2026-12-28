<!--
  One setting of a profile, with the same controls the Settings page uses.
  What the check says about it is shown with it.
-->
<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import LongDescription from "@/components/settings/LongDescription.svelte";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { editorKind, isInline } from "@/components/value/describe";
  import { Button, Chip, Notice, Row, scopeMeta } from "@/design-system";
  import type { JsonValue, ProfileFinding, Severity } from "@/lib/ipc";
  import { type ProfileRow, credentialsAt, editorFor, holdsList, isEmptyGroup, onceEach, organisationOnly } from "./model";

  interface Props {
    row: ProfileRow;
    editable: boolean;
    findings: readonly ProfileFinding[];
    /** A text or number setting that has nothing typed in it yet, or any more. */
    unfilled: boolean;
    /** Names this draft and setting, so typed text stays with them. */
    draftKey: string;
    suggestions?: readonly { name: string; description: string }[];
    onchange: (value: JsonValue) => void;
    /** The box was emptied: the setting stays and waits for a value. */
    onempty: () => void;
    onremove: () => void;
  }

  let { row, editable, findings, unfilled, draftKey, suggestions, onchange, onempty, onremove }: Props = $props();

  const entry = $derived(row.entry);
  // An emptied number box keeps being a number box, though nothing in it is a number.
  const kind = $derived(unfilled ? editorKind(entry?.value, entry?.understood ?? false) : editorFor(entry, row.value));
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

  // What the check says of an empty box adds nothing to "Type a value".
  const said = $derived(onceEach(unfilled ? findings.filter((finding) => !finding.blocks) : findings));

  /**
   * An editor saying "nothing here" does not take the setting out of the
   * profile: a list, a map or a box stays, ready to be filled again. Choosing
   * "Not set", or saving empty JSON, does.
   */
  function commit(value: JsonValue | undefined) {
    if (value !== undefined) onchange(value);
    else if (kind === "text" || kind === "number") onempty();
    else if (kind === "string-list") onchange([]);
    else if (kind === "string-map") onchange({});
    else onremove();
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
            onchange={commit}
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
    {#each said as finding (`${finding.code} ${finding.message}`)}
      {#if finding.blocks}
        <p class="text-danger-fg text-xs" role="alert">{finding.message}</p>
      {:else}
        <Notice tone={tones[finding.severity]}>{finding.message}</Notice>
      {/if}
    {/each}
    <!-- After the editor: a setting just added takes the focus to its first control, which must be the editor. -->
    {#if row.longDescription}<LongDescription text={row.longDescription} title={row.title} />{/if}
  </div>
{/snippet}

<!-- Can be focused from script, for where the focus goes when the setting above is taken out. -->
<div role="group" aria-label={row.title} data-setting={row.key} data-row={row.id} tabindex="-1">
  <!-- Descriptions hold long addresses, and this column is narrower than the Settings page. -->
  <Row
    class="break-words"
    title={row.title}
    description={row.description}
    below={row.longDescription || !inline || holdsList(row.value) || unfilled || findings.length > 0 ? below : undefined}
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
        <InlineValue {kind} spec={entry?.value} value={row.value} label={row.title} disabled={!editable} onchange={commit} />
      {/if}
      {#if editable}
        <Button variant="ghost" size="icon-sm" data-take-out aria-label={`Take ${row.title} out of the profile`} title="Take out of the profile" onclick={onremove}>
          <Trash2 />
        </Button>
      {/if}
    {/snippet}
  </Row>
</div>
