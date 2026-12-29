<!--
  One setting of a profile, with the same controls the Settings page uses.
  What the check says about it is shown with it.
-->
<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { editorKind, isInline, valueWords, withFound } from "@/components/value/describe";
  import { Button, Chip, CodeText, Row, RowMenu, scopeMeta } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { JsonValue, ProfileFinding, RuleList, Severity } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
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
  // A box whose usual values are known by name is chosen from, as on Claude settings.
  const offered = $derived(kind === "text" && suggestions && entry?.value ? withFound(entry.value, suggestions) : null);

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

  const nothing = $derived(isEmptyGroup(row.value));
  const entries = $derived(Array.isArray(row.value) ? row.value.map(String) : []);

  // A permission rule is said as the Permissions page says it, with the rule below.
  const ruleList = $derived(row.path.length === 2 && row.path[0] === "permissions" ? (["allow", "ask", "deny"] as const).find((list) => list === row.path[1]) : undefined);
  const rules = $derived(ruleList && !concealEditor ? entries : []);
  const reports = useCommand("permissions_explain", () => ({ rules: rules.map((rule) => ({ rule, list: ruleList as RuleList })) }), {
    enabled: () => rules.length > 0,
    staleTime: Infinity,
    keepPrevious: true,
  });
  /** Nothing for a rule that Claude Code would skip: only the rule itself is honest there. */
  function ruleWords(rule: string): string | undefined {
    const report = reports.data?.find((found) => found.analysis.rule === rule.trim());
    return report?.analysis.valid ? report.title : undefined;
  }

  /** A value that cannot be changed here, in words. */
  const plainValue = $derived(
    typeof row.value === "boolean" ? (row.value ? "On" : "Off") : kind === "choice" && typeof row.value === "string" ? valueWords(row.value, entry?.value?.accepted) : String(row.value),
  );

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
      {:else if !editable && kind === "string-list"}
        <!-- Plain lines: a list that cannot be changed needs no box of its own. -->
        {#if entries.length > 0}
          <ul aria-label={row.title} class="flex flex-col gap-2 text-xs wrap-anywhere">
            {#each entries as item, index (`${index} ${item}`)}
              {const said = $derived(ruleWords(item))}
              <li>
                {#if said}<span class="text-fg block">{said}</span>{/if}
                <code class={cn("block", said ? "text-fg-subtle" : "text-fg")}>{item}</code>
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        <!-- An empty list says so once, below. -->
        <div class={cn(nothing && "[&_p.text-fg-subtle]:hidden")}>
          <ComplexValue
            {kind}
            value={row.value}
            label={row.title}
            words={ruleList ? ruleWords : undefined}
            {draftKey}
            disabled={!editable}
            secretKeys={revealed ? [] : credentials}
            suggestions={editable ? suggestions : undefined}
            onchange={commit}
          />
        </div>
      {/if}
    {/if}
    {#if nothing}
      <p class="text-fg-muted text-xs">Nothing is in it yet, so applying the profile changes nothing here.</p>
    {:else if holdsList(row.value)}
      <p class="text-fg-muted text-xs">Applying the profile adds these to the list in the file. Nothing already there is removed.</p>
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
  <div class="flex flex-col gap-1.5">
    {#if row.longDescription}<p class="text-fg-muted max-w-[70ch] text-xs break-words"><CodeText text={row.longDescription} /></p>{/if}
    <code class="text-fg-subtle text-xs break-all">{row.key}</code>
  </div>
{/snippet}

{#snippet control()}
  {#if inline && concealed}
    <span class="text-fg-muted">{MASK}</span>
    <Button variant="outline" aria-label={`Show ${row.title}, including the credential`} onclick={() => (revealed = true)}>Show</Button>
  {:else if inline && editable}
    <!-- The same words as on the settings pages. A text with usual values stays a box here, unless its names are found on this computer. -->
    <InlineValue {kind} spec={offered ?? entry?.value} value={offered && row.value === "" ? undefined : row.value} label={row.title} words={kind === "choice" || offered !== null} onchange={commit} />
  {:else if inline}
    <span class="text-fg min-w-0 wrap-anywhere">{plainValue}</span>
  {/if}
{/snippet}

{#snippet menu()}
  <RowMenu label={`More for ${row.title}`} items={[{ label: "Take out of the profile", icon: Trash2, danger: true, onselect: onremove }]} />
{/snippet}

<!-- Can be focused from script, for where the focus goes when the setting above is taken out. -->
<div role="group" aria-label={row.title} data-setting={row.key} data-profile-row={row.id} tabindex="-1">
  <!-- What stands below belongs to the name above it: no line between the two. -->
  <Row
    class="break-words"
    joined
    title={row.title}
    description={row.description}
    meta={organisationOnly(entry) || entry?.globalConfig || onlySome || entry?.deprecated || entry?.status === "experimental" ? meta : undefined}
    control={inline ? control : undefined}
    menu={editable ? menu : undefined}
    {details}
    below={!inline || holdsList(row.value) || unfilled || findings.length > 0 ? below : undefined}
  />
</div>
