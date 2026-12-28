<!--
  One setting of a profile, with the same controls the Settings page uses.
  What the check says about it is shown with it.
-->
<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { editorKind, isInline } from "@/components/value/describe";
  import { Button, Chip, CodeText, Row, RowMenu, scopeMeta } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { JsonValue, ProfileFinding, Severity } from "@/lib/ipc";
  import { type ProfileRow, credentialsAt, editorFor, holdsList, isEmptyGroup, onceEach, organisationOnly } from "./model";

  interface Props {
    row: ProfileRow;
    editable: boolean;
    findings: readonly ProfileFinding[];
    /** A text or number setting that has nothing typed in it yet, or any more. */
    unfilled: boolean;
    /** Other rows of the card open for more: this one keeps their right edge. */
    keepEnd?: boolean;
    /** Names this draft and setting, so typed text stays with them. */
    draftKey: string;
    suggestions?: readonly { name: string; description: string }[];
    onchange: (value: JsonValue) => void;
    /** The box was emptied: the setting stays and waits for a value. */
    onempty: () => void;
    onremove: () => void;
  }

  let { row, editable, findings, unfilled, keepEnd = false, draftKey, suggestions, onchange, onempty, onremove }: Props = $props();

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

{#snippet meta()}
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

{#snippet below()}
  <div class="flex flex-col gap-2">
    {#if !inline}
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
    {/if}
    {#if holdsList(row.value)}
      <p class="text-fg-muted text-xs">Applying the profile adds these to the list in the file. Nothing already there is removed.</p>
    {/if}
    {#if editable && isEmptyGroup(row.value)}
      <p class="text-fg-muted text-xs">Nothing is in it yet, so applying the profile changes nothing here.</p>
    {/if}
    {#if unfilled}
      <p role="alert"><Chip tone="danger">Type a value, or take this setting out.</Chip></p>
    {/if}
    {#each said as finding (`${finding.code} ${finding.message}`)}
      <p role={finding.blocks || finding.severity !== "info" ? "alert" : "status"}>
        <Chip tone={finding.blocks ? "danger" : tones[finding.severity]} class="items-baseline whitespace-normal">
          <span class="min-w-0 wrap-anywhere"><CodeText text={finding.message} /></span>
        </Chip>
      </p>
    {/each}
  </div>
{/snippet}

{#snippet details()}
  <p class="text-fg-muted max-w-[70ch] text-xs break-words"><CodeText text={row.longDescription ?? ""} /></p>
{/snippet}

{#snippet control()}
  {#if inline && concealed}
    <span class="text-fg-muted">{MASK}</span>
    <Button variant="outline" size="sm" aria-label={`Show ${row.title}, including the credential`} onclick={() => (revealed = true)}>Show</Button>
  {:else if inline}
    <InlineValue {kind} spec={entry?.value} value={row.value} label={row.title} disabled={!editable} onchange={commit} />
  {/if}
{/snippet}

{#snippet menu()}
  <RowMenu label={`More for ${row.title}`} items={[{ label: "Take out of the profile", icon: Trash2, danger: true, onselect: onremove }]} />
{/snippet}

<!-- Can be focused from script, for where the focus goes when the setting above is taken out. -->
<div role="group" aria-label={row.title} data-setting={row.key} data-profile-row={row.id} tabindex="-1">
  <Row
    class={cn("break-words", keepEnd && "pe-[calc(var(--row-x)+var(--size-control-sm)+var(--spacing))]")}
    title={row.title}
    description={row.description}
    code={row.key}
    meta={organisationOnly(entry) || entry?.globalConfig || onlySome || entry?.deprecated || entry?.status === "experimental" ? meta : undefined}
    control={inline ? control : undefined}
    menu={editable ? menu : undefined}
    details={row.longDescription ? details : undefined}
    below={!inline || holdsList(row.value) || unfilled || findings.length > 0 ? below : undefined}
  />
</div>
