<!--
  One setting: its plain title and sentence, "Changed" when this file sets it,
  the control, and an arrow that opens the rest. Whose value shows, when it is
  another file's, and what is wrong with it stay on the closed row. Where it is
  set, its key, default, variable, documentation and removal are in the details.
-->
<script lang="ts">
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import { tick, untrack } from "svelte";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import { fileWords, fromWords, levelName, winsWords } from "@/components/levels";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { editorKind, isInline, memberNoun } from "@/components/value/describe";
  import { Button, Chip, CodeText, DetailList, Row, ScopeStack } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { ConfigScope, FileRef, JsonValue } from "@/lib/ipc";
  import { drafts } from "@/stores/drafts.svelte";
  import { session } from "@/stores/session.svelte";
  import DocLink from "./DocLink.svelte";
  import KeyFact from "./KeyFact.svelte";
  import { type LevelValue, type ScopeView, type SettingItem, isOrganisationOnly, isUnknown, valueText } from "./model";
  import Prose from "./Prose.svelte";

  interface Props {
    item: SettingItem;
    scope: ScopeView;
    /** The file this level is stored in; absent for the combined view. */
    file: FileRef | undefined;
    /** False when the scope cannot be edited (managed, effective, no file access). */
    editable: boolean;
    /** Briefly highlight the row (arrived from search). */
    highlighted?: boolean;
    /** The chosen project's name, for the words that speak of its files. */
    project?: string | null;
    /** The group already says that only an organisation can set its settings. */
    organisationSaid?: boolean;
    /** Names found on this computer: the variables of a map, or more values for a setting that takes any text. */
    suggestions?: readonly { name: string; description: string }[];
    /** May return a promise that settles when the save attempt is over. */
    onchange: (item: SettingItem, value: JsonValue | undefined) => unknown;
  }

  let { item, scope, file, editable, highlighted = false, project = null, organisationSaid = false, suggestions, onchange }: Props = $props();

  const entry = $derived(item.entry);
  // A key nothing describes has no plain name: its own is the honest one.
  const unknown = $derived(isUnknown(item));
  const name = $derived(unknown ? item.key : item.title);
  const kind = $derived(editorKind(entry?.value, entry?.understood ?? false));
  const inline = $derived(isInline(kind));
  const defaultValue = $derived(entry?.value?.default ?? undefined);
  // What applies when this scope does not set the value. The organisation's
  // view shows what the organisation sets and nothing else.
  const fallback = $derived(scope === "managed" ? undefined : item.effective !== undefined ? item.effective : defaultValue);
  const shownValue = $derived(scope === "effective" ? item.effective : item.here);
  const allowedHere = $derived(scope === "effective" || !entry || entry.scopes.length === 0 || entry.scopes.includes(scope as ConfigScope));
  // In the combined view every value is set somewhere, so the word would say nothing.
  const changed = $derived(scope !== "effective" && shownValue !== undefined);

  const contributors = $derived([...new Set((item.resolution?.contributions ?? []).map((contribution) => contribution.scope))]);
  const ignoredScopes = $derived((item.resolution?.ignored ?? []).map((ignored) => ignored.scope));
  const winner = $derived(item.resolution?.winner ?? null);
  const joined = $derived(item.resolution?.merge === "concat");

  // A value holding a credential stays hidden until asked for, one file (or
  // one project's combined view) at a time.
  const MASK = "••••••••";
  const place = $derived(`${file ? `${file.environment}:${file.path}` : `${session.environment}:${session.projectId}:effective`}#${item.key}`);
  let revealed = $state<string | null>(null);
  const credentials = $derived(scope === "effective" ? item.credentials.effective : item.credentials.here);
  const concealed = $derived(revealed !== place && shownValue !== undefined && credentials.length > 0);
  // What applies from elsewhere is only ever a hint here, so it is never revealed in place.
  const fallbackHidden = $derived(item.credentials.effective.length > 0);
  // Where nothing is set and nothing is known to apply, one word in every view.
  // The organisation's view speaks of its own file only, so there it is "Not set".
  const unsetWords = $derived(inline && scope !== "managed" ? ((kind === "text" && entry?.value?.placeholder) || "Default") : null);
  const fallbackText = $derived(
    fallbackHidden && typeof fallback === "string" ? MASK : fallback === undefined && unsetWords ? unsetWords : valueText(fallback, entry, item.key),
  );
  // A map masks its own entries, each with a button to show it.
  const concealEditor = $derived(concealed && (kind !== "string-map" || credentials.includes("")));

  // Opens the other setting at the same level, where it can be changed.
  const needsLink = $derived(item.needs ? `#/settings?${new URLSearchParams(scope === "user" ? { key: item.needs.setting } : { scope, key: item.needs.setting })}` : "");

  // The longer explanation from the documentation, shown with the editor.
  const details = $derived.by(() => {
    const raw = entry?.raw;
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return null;
    return typeof raw.details === "string" && raw.details !== (item.longDescription ?? item.description) ? raw.details : null;
  });

  /** Whose value the row shows, when it is not this level's own. */
  const source = $derived.by(() => {
    if (scope === "effective") return winner === null ? null : fromWords(winner, project);
    if (scope === "managed" || item.state !== "inherited") return null;
    const used = item.levels.map((level) => level.scope).filter((level) => !ignoredScopes.includes(level));
    const only = winner ?? (used.length === 1 ? used[0] : undefined);
    return only ? fromWords(only, project) : "From several files";
  });
  const listedFiles = $derived((entry?.scopes ?? []).map((allowed) => fileWords(allowed, project)).join(" or "));
  /** Why the value cannot be set at this level. Nothing where the group has said it. */
  const elsewhere = $derived.by(() => {
    if (!entry || allowedHere) return null;
    if (!isOrganisationOnly(entry)) return `Can be set only in ${listedFiles}.`;
    return organisationSaid && item.here === undefined ? null : "Only your organisation can set this.";
  });
  const notes = $derived(
    item.state === "overridden" ||
      item.state === "ignored" ||
      item.state === "combined" ||
      source !== null ||
      item.ignoredReason !== null ||
      item.needs !== null ||
      elsewhere !== null ||
      !!entry?.deprecated ||
      entry?.status === "experimental",
  );

  // "manual" is another name for asking first: offered only where a file has it already.
  const spec = $derived.by(() => {
    const value = entry?.value;
    if (value && kind === "text" && suggestions) {
      // The names found on this computer follow the built-in ones, each once.
      const builtIn = value.accepted.map((option) => option.value);
      const found = suggestions
        .filter((one, at) => !builtIn.includes(one.name) && suggestions.findIndex((other) => other.name === one.name) === at)
        .map((one) => ({ value: one.name, description: one.description }));
      return { ...value, accepted: [...value.accepted, ...found] };
    }
    if (!value || item.key !== "permissions.defaultMode" || item.here === "manual" || item.effective === "manual") return value;
    return { ...value, accepted: value.accepted.filter((option) => option.value !== "manual") };
  });
  // A value shown in plain words is also said as it is written in the file.
  const writtenAs = $derived(
    kind === "choice" && !concealed && typeof shownValue === "string" && valueText(shownValue, entry, item.key) !== shownValue ? shownValue : null,
  );
  const folders = $derived(item.key === "permissions.additionalDirectories");

  // What the members of a list are called: "Add a rule", "Folders in other files apply too."
  const [noun, nouns] = $derived(memberNoun(item.key));

  // Text typed for this row and not saved brings its editor back into view.
  let open = $state(untrack(() => !inline && drafts.get(place) !== undefined));
  let element = $state<HTMLElement | null>(null);
  const focusTitle = () => element?.querySelector<HTMLElement>("[data-row-title]")?.focus({ preventScroll: true });

  // The tint points the row out and then goes; the focus ring stays.
  let faded = $state(false);
  $effect(() => {
    if (!highlighted) return;
    faded = false;
    const timer = setTimeout(() => (faded = true), 2000);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (highlighted && element) {
      element.scrollIntoView({ block: "center" });
      untrack(focusTitle);
      if (!inline) open = true;
    }
  });

  /** Takes the value out of this file. The button that did it goes with the value. */
  async function remove() {
    await onchange(item, undefined);
    await tick();
    if (!document.activeElement || document.activeElement === document.body) focusTitle();
  }

  const removeWords = $derived(scope === "effective" ? "this file" : fileWords(scope, project));
  const removable = $derived(editable && item.here !== undefined);

  /** What one file's value means for the value in effect. */
  function role(level: LevelValue): string {
    if (ignoredScopes.includes(level.scope)) return "Ignored";
    if (joined) return "Included";
    return winner === null || winner === level.scope ? "In use" : "Not used";
  }
</script>

{#snippet notesContent()}
  {#if item.state === "overridden" && winner}
    <Chip tone="warning" title="A file that takes precedence sets this too, so the value here is not used">{winsWords(winner, project)}</Chip>
  {:else if item.state === "ignored"}
    <Chip tone="warning">Ignored here</Chip>
  {:else if item.state === "combined"}
    <Chip title="Lists from every file are added up">Combined from {contributors.length} files</Chip>
  {/if}
  {#if source}<span class="text-fg-muted text-xs">{source}</span>{/if}
  {#if entry?.deprecated}<Chip tone="warning" title={entry.deprecated}>Deprecated</Chip>{/if}
  {#if entry?.status === "experimental"}<Chip>Experimental</Chip>{/if}
  <!-- A warning only where the file holds a value that is then not honoured. -->
  {#if elsewhere && item.here !== undefined}
    <Chip tone="warning">{elsewhere}</Chip>
  {:else if elsewhere}
    <span class="text-fg-muted basis-full text-xs">{elsewhere}</span>
  {/if}
  {#if item.ignoredReason}
    <!-- The combined view has no "here": the chip says that a file holds a value that is not used. -->
    {#if item.state !== "ignored"}<Chip tone="warning">A value is ignored</Chip>{/if}
    <p class="text-fg-muted basis-full pl-3.75 text-xs"><CodeText text={item.ignoredReason} /></p>
  {/if}
  {#if item.needs}
    <p class="text-fg-muted basis-full text-xs">
      Has no effect while
      <a class="text-fg font-medium underline underline-offset-2" href={needsLink}>{item.needs.title}</a>
      {item.needs.condition} in these settings files.
    </p>
  {/if}
{/snippet}

{#snippet plain(text: string)}
  <span class="text-fg-muted max-w-56 truncate tabular-nums" title={text}>{text}</span>
{/snippet}

{#snippet valueControl()}
  {#if inline && concealed}
    <span class="text-fg-muted">{MASK}</span>
    <Button variant="outline" aria-label={`Show ${name}, including the credential`} onclick={() => (revealed = place)}>Show</Button>
  {:else if inline && editable && allowedHere}
    <InlineValue
      {kind}
      {spec}
      value={item.here}
      fallback={fallbackHidden && typeof fallback === "string" ? MASK : fallback}
      label={name}
      words
      unset="Default"
      onchange={(value) => onchange(item, value)}
    />
  {:else if inline}
    {@render plain(shownValue === undefined ? fallbackText : valueText(shownValue, entry, item.key))}
  {:else if editable && allowedHere}
    <Button variant="outline" aria-expanded={open} onclick={() => (open = !open)}>
      {shownValue === undefined ? (folders ? "Add folder" : "Add") : concealed && typeof shownValue === "string" ? MASK : valueText(shownValue, entry, item.key)}
    </Button>
  {:else}
    <!-- Nothing to press: a box round the words would say otherwise. -->
    {@render plain(concealed && typeof shownValue === "string" ? MASK : valueText(shownValue, entry, item.key))}
  {/if}
{/snippet}

{#snippet control()}
  {#if removable}
    <!-- Takes no width of its own: it shows in the gap while the row is pointed at or holds the focus. -->
    <Button
      variant="ghost"
      size="icon-sm"
      class="-ml-control-sm opacity-0 focus-visible:opacity-100 max-[44rem]:order-last max-[44rem]:ml-0 [[data-row]:focus-within_&]:opacity-100 [[data-row]:hover_&]:opacity-100"
      aria-label={`Remove ${name} from ${removeWords}`}
      title={`Remove from ${removeWords}`}
      onclick={remove}
    >
      <RotateCcw />
    </Button>
  {/if}
  {@render valueControl()}
{/snippet}

{#snippet more()}
  <div class="flex flex-col gap-3">
    {#if !inline}
      <div class="min-w-0">
        {#if concealEditor}
          <HiddenCredential shown={MASK} onreveal={() => (revealed = place)} />
        {:else}
          <ComplexValue
            {kind}
            value={shownValue}
            label={name}
            draftKey={place}
            disabled={!editable || !allowedHere || scope === "effective"}
            secretKeys={revealed === place ? [] : credentials}
            placeholder={kind === "string-list" ? `Add ${/^[aeiou]/.test(noun) ? "an" : "a"} ${noun}` : undefined}
            {suggestions}
            onchange={(value) => onchange(item, value)}
          />
        {/if}
        {#if details}<div class="mt-2"><Prose text={details} /></div>{/if}
        {#if scope !== "effective" && item.state === "combined"}
          <p class="text-fg-muted mt-2 text-xs">{nouns.charAt(0).toUpperCase() + nouns.slice(1)} in other files apply too.</p>
        {/if}
      </div>
    {/if}
    {#if item.longDescription}<Prose text={item.longDescription} />{/if}
    <DetailList>
      <KeyFact name={item.key} />
      {#if writtenAs !== null}
        <dt>Written as</dt>
        <dd><code class="wrap-anywhere">{writtenAs}</code></dd>
      {/if}
      <dt>Set in</dt>
      <dd>
        {#if item.levels.length === 0}
          No settings file
        {:else}
          <div class="flex min-w-0 items-start gap-3">
            <!-- The same at a glance. The list beside it says it, so the mark is not read out. -->
            <span class="flex h-(--type-xs-line) shrink-0 items-center" aria-hidden="true">
              <ScopeStack {contributors} winner={item.resolution?.winner ?? null} ignored={ignoredScopes} combined={item.resolution?.merge === "concat"} />
            </span>
            <ul class="min-w-0" aria-label={`Where ${name} is set`}>
              {#each item.levels as level (level.scope)}
                {const used = $derived(role(level))}
                <li class="flex flex-wrap gap-x-2">
                  <span class="text-fg-muted">{levelName(level.scope, project)}:</span>
                  <!-- How many there are is no secret, so a map or a list is counted even when it holds one. -->
                  <span class="wrap-anywhere">
                    {level.hidden && typeof level.value !== "object" ? MASK : valueText(level.value, entry, item.key)}
                  </span>
                  <span class={cn(used === "In use" || used === "Included" ? "text-fg font-medium" : "text-fg-subtle")}>{used}</span>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </dd>
      {#if scope === "effective"}
        <dt>Which wins</dt>
        <dd>
          {joined
            ? "Lists from every file are added up."
            : "Your organisation, then you in this project only, then everyone on this project, then you in every project."}
        </dd>
      {/if}
      {#if file}
        <dt>{item.here !== undefined ? "Saved in" : "File"}</dt>
        <dd><code class="wrap-anywhere">{file.path}</code></dd>
      {/if}
      {#if item.here === undefined && scope !== "effective"}
        <dt>Now</dt>
        <dd>
          {#if item.levels.length > 0}
            Not set here. Another file's value applies.
          {:else}
            Not set. Claude Code uses its default.
          {/if}
        </dd>
      {/if}
      {#if defaultValue !== undefined}
        <dt>Default</dt>
        <dd class="wrap-anywhere">{valueText(defaultValue, entry, item.key)}</dd>
      {/if}
      {#if entry?.envVar}
        <dt>Variable</dt>
        <dd>
          <code class="wrap-anywhere">{entry.envVar}</code>
          <span class="text-fg-muted">takes precedence when set</span>
        </dd>
      {/if}
      {#if entry && entry.scopes.length > 0 && entry.scopes.length < 4}
        <dt>Works in</dt>
        <dd class="first-letter:uppercase">{listedFiles} only</dd>
      {/if}
      {#if entry?.deprecated}
        <dt>Deprecated</dt>
        <dd class="wrap-anywhere">{entry.deprecated}</dd>
      {/if}
    </DetailList>
    {#if entry?.docUrl || removable}
      <div class="flex flex-wrap items-center gap-3">
        {#if entry?.docUrl}<DocLink url={entry.docUrl} />{/if}
        {#if removable}
          <!-- Pulled out by its own padding, so that its words end where the controls do. -->
          <Button variant="ghost" size="sm" class="text-danger-fg -mr-3 ml-auto" onclick={remove}>Remove from {removeWords}</Button>
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

<div bind:this={element} class={cn("transition-colors duration-700", highlighted && !faded && "bg-selected")} data-setting={item.key}>
  <Row
    title={name}
    mono={unknown}
    description={item.description}
    code={session.advanced && !unknown ? item.key : undefined}
    titleAside={changed ? changedWord : undefined}
    meta={notes ? notesContent : undefined}
    {control}
    details={more}
    bind:open
  />
</div>

{#snippet changedWord()}<span title={scope === "effective" ? "Set in a settings file" : "Set in this file"}>Changed</span>{/snippet}
