<!--
  One setting: its plain title and sentence, "Changed" when this file sets it,
  the control, and an arrow that opens the rest. What is wrong with the value
  stays on the closed row. Where it is set, its key, default, variable,
  documentation and removal are in the details.
-->
<script lang="ts">
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import { tick, untrack } from "svelte";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { editorKind, isInline, summarise } from "@/components/value/describe";
  import { Button, Chip, DetailList, Row, ScopeStack, scopeMeta } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { ConfigScope, FileRef, JsonValue } from "@/lib/ipc";
  import { drafts } from "@/stores/drafts.svelte";
  import { session } from "@/stores/session.svelte";
  import DocLink from "./DocLink.svelte";
  import KeyFact from "./KeyFact.svelte";
  import { type LevelValue, type ScopeView, type SettingItem, isUnknown } from "./model";

  interface Props {
    item: SettingItem;
    scope: ScopeView;
    /** The file this level is stored in; absent for the combined view. */
    file: FileRef | undefined;
    /** False when the scope cannot be edited (managed, effective, no file access). */
    editable: boolean;
    /** Briefly highlight the row (arrived from search). */
    highlighted?: boolean;
    /** Known names, for a map such as environment variables. */
    suggestions?: readonly { name: string; description: string }[];
    /** May return a promise that settles when the save attempt is over. */
    onchange: (item: SettingItem, value: JsonValue | undefined) => unknown;
  }

  let { item, scope, file, editable, highlighted = false, suggestions, onchange }: Props = $props();

  const entry = $derived(item.entry);
  // A key nothing describes has no plain name: its own is the honest one.
  const unknown = $derived(isUnknown(item));
  const name = $derived(unknown ? item.key : item.title);
  const kind = $derived(editorKind(entry?.value, entry?.understood ?? false));
  const inline = $derived(isInline(kind));
  const defaultValue = $derived(entry?.value?.default ?? undefined);
  // What applies when this scope does not set the value.
  const fallback = $derived(item.effective !== undefined ? item.effective : defaultValue);
  const shownValue = $derived(scope === "effective" ? item.effective : item.here);
  const allowedHere = $derived(scope === "effective" || !entry || entry.scopes.length === 0 || entry.scopes.includes(scope as ConfigScope));
  const changed = $derived(shownValue !== undefined);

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
  const fallbackText = $derived(fallbackHidden && typeof fallback === "string" ? MASK : summarise(fallback));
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

  const inherited = $derived(item.state === "inherited" && !inline);
  const notes = $derived(
    item.state === "overridden" ||
      item.state === "ignored" ||
      item.state === "combined" ||
      inherited ||
      (scope === "effective" && winner !== null) ||
      item.ignoredReason !== null ||
      item.needs !== null ||
      !allowedHere ||
      !!entry?.deprecated ||
      entry?.status === "experimental",
  );

  // Text typed for this row and not saved brings its editor back into view.
  let open = $state(untrack(() => !inline && drafts.get(place) !== undefined));
  let element = $state<HTMLElement | null>(null);
  const focusTitle = () => element?.querySelector<HTMLElement>("[data-row-title]")?.focus({ preventScroll: true });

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

  const removeWords = $derived(scope === "effective" ? "this file" : `${scopeMeta[scope].label.toLowerCase()} settings`);
  const removable = $derived(editable && item.here !== undefined);

  /** What one file's value means for the value in effect. */
  function role(level: LevelValue): string {
    if (ignoredScopes.includes(level.scope)) return "Ignored";
    if (joined) return "Joined";
    return winner === null || winner === level.scope ? "In use" : "Not used";
  }
</script>

{#snippet notesContent()}
  {#if item.state === "overridden" && winner}
    <Chip tone="warning" title="A higher-precedence file sets this too, so the value here is not used">Overridden by {scopeMeta[winner].label}</Chip>
  {:else if item.state === "ignored"}
    <Chip tone="warning">Ignored here</Chip>
  {:else if item.state === "combined"}
    <Chip title="Lists from every file are joined together">Combined from {contributors.length} files</Chip>
  {:else if inherited}
    <Chip>{winner ? `From ${scopeMeta[winner].label}` : "Set in other files"}</Chip>
  {/if}
  {#if scope === "effective" && winner}<Chip>From {scopeMeta[winner].label}</Chip>{/if}
  {#if entry?.deprecated}<Chip tone="warning" title={entry.deprecated}>Deprecated</Chip>{/if}
  {#if entry?.status === "experimental"}<Chip>Experimental</Chip>{/if}
  {#if entry && !allowedHere}
    <Chip tone="warning" title="Claude Code only honours this key in the files listed">
      Only works in {entry.scopes.map((allowed) => scopeMeta[allowed].label.toLowerCase()).join(" or ")} settings
    </Chip>
  {/if}
  {#if item.ignoredReason}<p class="text-warning-fg basis-full text-xs">{item.ignoredReason}</p>{/if}
  {#if item.needs}
    <p class="text-fg-muted basis-full text-xs">
      Has no effect while
      <a class="text-fg font-medium underline underline-offset-2" href={needsLink}>{item.needs.title}</a>
      {item.needs.condition} in these settings files.
    </p>
  {/if}
{/snippet}

{#snippet valueControl()}
  {#if inline && concealed}
    <span class="text-fg-muted">{MASK}</span>
    <Button variant="outline" size="sm" aria-label={`Show ${name}, including the credential`} onclick={() => (revealed = place)}>Show</Button>
  {:else if inline}
    {#if editable && allowedHere}
      <InlineValue {kind} spec={entry?.value} value={item.here} fallback={fallbackHidden && typeof fallback === "string" ? MASK : fallback} label={name} onchange={(value) => onchange(item, value)} />
    {:else}
      {const text = $derived(shownValue === undefined ? fallbackText : summarise(shownValue))}
      <span class="text-fg-muted max-w-56 truncate tabular-nums" title={text}>{text}</span>
    {/if}
  {:else}
    <Button variant="outline" size="sm" aria-expanded={open} onclick={() => (open = !open)}>
      {shownValue === undefined ? (scope === "effective" || !editable ? "Not set" : "Add") : concealed && typeof shownValue === "string" ? MASK : summarise(shownValue)}
    </Button>
  {/if}
{/snippet}

{#snippet control()}
  {#if removable}
    <!-- Takes no width of its own: it shows in the gap while the row is pointed at or holds the focus. -->
    <Button
      variant="ghost"
      size="icon-sm"
      class="-ml-control-sm opacity-0 focus-visible:opacity-100 [[data-row]:focus-within_&]:opacity-100 [[data-row]:hover_&]:opacity-100"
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
            {suggestions}
            onchange={(value) => onchange(item, value)}
          />
        {/if}
        {#if details}<p class="text-fg-muted mt-2 max-w-[68ch] text-xs">{details}</p>{/if}
        {#if scope !== "effective" && item.state === "combined"}
          <p class="text-fg-muted mt-2 text-xs">Entries in other files apply as well. Choose "what applies now" to see the combined list.</p>
        {/if}
      </div>
    {/if}
    {#if item.longDescription}<p class="max-w-[68ch] text-xs wrap-break-word">{item.longDescription}</p>{/if}
    <DetailList compact>
      <KeyFact name={item.key} />
      <dt>Set in</dt>
      <dd>
        {#if item.levels.length === 0}
          No settings file
        {:else}
          <div class="flex items-start gap-3">
            <ScopeStack {contributors} {winner} ignored={ignoredScopes} combined={joined} class="shrink-0" />
            <ul class="min-w-0 flex-1" aria-label={`Where ${name} is set`}>
              {#each item.levels as level (level.scope)}
                {const used = $derived(role(level))}
                <li class="flex flex-wrap gap-x-2">
                  <span class="text-fg-muted">{scopeMeta[level.scope].affects}:</span>
                  <span class="wrap-anywhere">{level.hidden ? MASK : summarise(level.value)}</span>
                  <span class={cn(used === "In use" || used === "Joined" ? "text-fg font-medium" : "text-fg-subtle")}>{used}</span>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </dd>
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
        <dd class="wrap-anywhere">{summarise(defaultValue)}</dd>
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
        <dd>{entry.scopes.map((allowed) => scopeMeta[allowed].label).join(", ")} settings only</dd>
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
          <Button variant="ghost" size="sm" class="text-danger-fg ml-auto" onclick={remove}>Remove from {removeWords}</Button>
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

<div bind:this={element} class={cn("transition-colors duration-700", highlighted && "bg-brand-subtle")} data-setting={item.key}>
  <Row
    title={name}
    mono={unknown}
    description={item.description}
    code={session.advanced && !unknown ? item.key : undefined}
    muted={item.state === "overridden" || item.state === "ignored"}
    titleAside={changed ? changedWord : undefined}
    meta={notes ? notesContent : undefined}
    {control}
    details={more}
    bind:open
  />
</div>

{#snippet changedWord()}<span title={scope === "effective" ? "Set in a settings file" : "Set in this file"}>Changed</span>{/snippet}
