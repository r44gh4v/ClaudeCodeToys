<!--
  A setting on the Permissions page as a plain row: its name, one line, the
  value and "...". The key, the default, where it is set and the longer
  explanation are in the details the menu opens.
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { toast } from "svelte-sonner";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import { inheritedFrom, levelName } from "@/components/levels";
  import type { ScopeView, SettingItem } from "@/components/settings/model";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { editorKind, isInline, summarise } from "@/components/value/describe";
  import { Button, Chip, CodeText, DetailList, Row, RowMenu, type RowMenuItem, Select, SelectContent, SelectItem, SelectTrigger, Switch, scopeSentence } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { type ConfigScope, type FileRef, type JsonValue, backend } from "@/lib/ipc";
  import { session } from "@/stores/session.svelte";
  import { modeWord } from "./rules";

  interface Props {
    item: SettingItem;
    scope: ScopeView;
    /** The file this level is stored in; absent for the combined view. */
    file: FileRef | undefined;
    editable: boolean;
    /** The chosen project, to name its levels. */
    project: string | null;
    /** May return a promise that settles when the save attempt is over. */
    onchange: (item: SettingItem, value: JsonValue | undefined) => unknown;
  }

  let { item, scope, file, editable, project, onchange }: Props = $props();

  const entry = $derived(item.entry);
  const isMode = $derived(item.key === "permissions.defaultMode");
  const kind = $derived(editorKind(entry?.value, entry?.understood ?? false));
  const inline = $derived(isInline(kind));
  const defaultValue = $derived(entry?.value?.default ?? undefined);
  // What applies when this level does not set the value.
  const fallback = $derived(item.effective !== undefined ? item.effective : defaultValue);
  const shownValue = $derived(scope === "effective" ? item.effective : item.here);
  const allowedHere = $derived(scope === "effective" || !entry || entry.scopes.length === 0 || entry.scopes.includes(scope as ConfigScope));
  const changeable = $derived(editable && allowedHere && scope !== "effective");

  // A value holding a credential stays hidden until asked for, one file (or
  // one project's combined view) at a time.
  const MASK = "••••••••";
  // The choice that takes the value out of this file.
  const UNSET = "\u0000unset";
  const place = $derived(`${file ? `${file.environment}:${file.path}` : `${session.environment}:${session.projectId}:effective`}#${item.key}`);
  let revealed = $state<string | null>(null);
  const credentials = $derived(scope === "effective" ? item.credentials.effective : item.credentials.here);
  const concealed = $derived(revealed !== place && shownValue !== undefined && credentials.length > 0);
  const fallbackHidden = $derived(item.credentials.effective.length > 0);
  // A map masks its own entries, each with a button to show it.
  const concealEditor = $derived(concealed && (kind !== "string-map" || credentials.includes("")));

  /** A value as a word or two. */
  function words(value: JsonValue | undefined): string {
    if (value === undefined) return inline ? "Not set" : "None";
    if (isMode && typeof value === "string") return modeWord(value);
    return summarise(value);
  }
  // At one level a value from somewhere else is never shown as this level's own.
  const readText = $derived.by(() => {
    if (scope !== "effective" && item.here === undefined) return "Not set here";
    const value = shownValue ?? fallback;
    const hidden = typeof value === "string" && (shownValue === undefined ? fallbackHidden : concealed);
    return hidden ? MASK : words(value);
  });
  // A control that shows what another file sets says whose it is.
  const inherited = $derived(changeable && inline && item.here === undefined && item.resolution?.winner ? inheritedFrom(item.resolution.winner) : null);
  // A list is joined from every file, which the entries here do not show.
  const joined = $derived(scope !== "effective" && item.resolution?.merge === "concat" && item.resolution.contributions.some((each) => each.scope !== scope));

  // Another name for "manual", offered only where a file has it already.
  const modes = $derived(
    (entry?.value?.accepted ?? []).filter((option) => option.value !== "manual" || item.here === "manual" || item.effective === "manual"),
  );

  // Folders are counted as folders; other lists and maps as entries.
  const folders = $derived(item.key === "permissions.additionalDirectories");
  const listText = $derived.by(() => {
    if (shownValue === undefined) return folders ? "Add folder" : "Add";
    if (concealed && typeof shownValue === "string") return MASK;
    if (folders && Array.isArray(shownValue)) return `${shownValue.length} ${shownValue.length === 1 ? "folder" : "folders"}`;
    return summarise(shownValue);
  });

  // The list, map or raw value under the row.
  let entries = $state(false);
  // The details, asked for from the menu.
  let about = $state(false);

  // The longer explanation from the documentation.
  const details = $derived.by(() => {
    const raw = entry?.raw;
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return null;
    return typeof raw.details === "string" && raw.details !== (item.longDescription ?? item.description) ? raw.details : null;
  });
  // An address in running text is offered as a button instead.
  const LINK = /\s*See\s+(https:\/\/\S+?)\.?(?=\s|$)/g;
  const longer = $derived([item.longDescription, details].filter((text): text is string => Boolean(text)));
  const documentation = $derived(entry?.docUrl ?? longer.flatMap((text) => [...text.matchAll(LINK)].map((match) => match[1]))[0]);
  const contributions = $derived(item.resolution?.contributions ?? []);
  const masked = $derived(item.credentials.effective.length > 0 || item.credentials.here.length > 0);

  // Opens the other setting at the same level, where it can be changed.
  const needsLink = $derived(item.needs ? `#/settings?${new URLSearchParams(scope === "user" ? { key: item.needs.setting } : { scope, key: item.needs.setting })}` : "");

  const overriddenBy = $derived(item.state === "overridden" ? (item.resolution?.winner ?? null) : null);
  const onlyIn = $derived(entry && !allowedHere ? entry.scopes.map((allowed) => scopeSentence(allowed, project ?? "a project")).join(" or ") : null);
  const flagged = $derived(Boolean(overriddenBy || item.state === "ignored" || onlyIn || entry?.deprecated || entry?.status === "experimental" || item.ignoredReason || item.needs));

  const menu = $derived<RowMenuItem[]>([
    { label: about ? "Hide details" : "Show details", onselect: () => (about = !about) },
    ...(!inline && !changeable && shownValue !== undefined ? [{ label: entries ? "Hide the entries" : "Show the entries", onselect: () => (entries = !entries) }] : []),
    { label: "Copy the key", onselect: () => void navigator.clipboard.writeText(item.key).catch(() => toast.error("The key could not be copied.")) },
    ...(documentation ? [{ label: "Open the documentation", onselect: () => openDocumentation(documentation) }] : []),
    ...(editable && item.here !== undefined && scope !== "effective"
      ? [{ label: `Remove from "${levelName(scope as ConfigScope, project)}"`, danger: true, onselect: () => void onchange(item, undefined) }]
      : []),
  ]);

  function openDocumentation(url: string) {
    void backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: url }));
  }
</script>

{#snippet states()}
  {#if overriddenBy}<Chip tone="warning" class="whitespace-normal" title="A higher-priority file sets this too, so the value here is not used">Overridden by {scopeSentence(overriddenBy, project ?? "this project")}</Chip>{/if}
  {#if item.state === "ignored"}<Chip tone="warning">Ignored here</Chip>{/if}
  {#if onlyIn}<Chip tone="warning" class="whitespace-normal" title="Claude Code only honours this key in the files listed">Only works for {onlyIn}</Chip>{/if}
  {#if entry?.deprecated}<Chip tone="warning" title={entry.deprecated}>Deprecated</Chip>{/if}
  {#if entry?.status === "experimental"}<Chip tone="info">Experimental</Chip>{/if}
  {#if item.ignoredReason}<span class="text-fg-muted basis-full text-xs"><CodeText text={item.ignoredReason} /></span>{/if}
  {#if item.needs}
    <span class="text-fg-muted basis-full text-xs">
      Has no effect while <a class="text-fg font-medium underline underline-offset-2" href={needsLink}>{item.needs.title}</a>
      {item.needs.condition} in these settings files.
    </span>
  {/if}
{/snippet}

{#snippet control()}
  {#if inline && concealed}
    <span class="text-fg-muted">{MASK}</span>
    <Button variant="outline" size="sm" aria-label={`Show ${item.title}, including the credential`} onclick={() => (revealed = place)}>Show</Button>
  {:else if !changeable}
    <span class="text-fg-muted max-w-56 truncate text-xs" title={readText}>{readText}</span>
  {:else if isMode}
    {const current = $derived(typeof item.here === "string" ? item.here : UNSET)}
    <Select type="single" bind:value={() => current, (next) => void onchange(item, next === UNSET ? undefined : next)}>
      <SelectTrigger aria-label={item.title} class="w-field">
        <span class={cn("truncate", current === UNSET && "text-fg-subtle")}>{current !== UNSET ? modeWord(current) : typeof fallback === "string" ? modeWord(fallback) : "Not set"}</span>
      </SelectTrigger>
      <SelectContent class="max-w-96">
        <SelectItem value={UNSET} label="Not set"><span class="text-fg-muted">Not set</span></SelectItem>
        {#each modes as option (option.value)}
          <SelectItem value={option.value} label={modeWord(option.value)}>
            <div class="min-w-0">
              <div>{modeWord(option.value)}</div>
              {#if option.description}<div class="text-fg-muted text-caption whitespace-normal">{option.description}</div>{/if}
            </div>
          </SelectItem>
        {/each}
        {#if current !== UNSET && !modes.some((option) => option.value === current)}
          <SelectItem value={current} label={current}>{current} <span class="text-fg-muted text-xs">(not a listed value)</span></SelectItem>
        {/if}
      </SelectContent>
    </Select>
  {:else if kind === "switch"}
    <span class="text-fg-muted text-xs" aria-hidden="true">{(item.here ?? fallback) === true ? "On" : "Off"}</span>
    <Switch aria-label={item.title} bind:checked={() => (item.here ?? fallback) === true, (checked) => void onchange(item, checked)} />
  {:else if inline}
    <InlineValue {kind} spec={entry?.value} value={item.here} fallback={fallbackHidden && typeof fallback === "string" ? MASK : fallback} label={item.title} onchange={(value) => onchange(item, value)} />
  {:else}
    <!-- The size of a select, so that the controls of one card are alike. -->
    <Button
      variant="outline"
      aria-expanded={entries}
      aria-label={shownValue === undefined ? (folders ? `Add folder: ${item.title}` : `Add to ${item.title}`) : `Show ${item.title}: ${listText}`}
      onclick={() => (entries = !entries)}
    >
      {listText}
      {#if shownValue !== undefined}<ChevronDown class={cn("transition-transform", entries && "rotate-180")} />{/if}
    </Button>
  {/if}
{/snippet}

{#snippet more()}
  <RowMenu label={`More actions for ${item.title}`} items={menu} />
{/snippet}

{#snippet below()}
  {#if about}
    <div class="flex flex-col gap-3" data-setting-details>
      <DetailList>
        <dt>Key</dt>
        <dd><code class="break-all">{item.key}</code></dd>
        {#if isMode && typeof shownValue === "string"}
          <dt>Written as</dt>
          <dd><code class="break-all">{shownValue}</code></dd>
        {/if}
        {#if defaultValue !== undefined}
          <dt>Default</dt>
          <dd>{words(defaultValue)}</dd>
        {/if}
        <dt>Set in</dt>
        <dd>
          <div class="min-w-0">
            {#each contributions as contribution, index (index)}
              <div>{levelName(contribution.scope, project)}: {masked && typeof contribution.value === "string" ? MASK : words(contribution.value)}</div>
            {:else}
              No file sets it.
            {/each}
            {#if contributions.length > 1 && item.resolution?.merge === "concat"}<p class="text-fg-muted">The entries of every file apply together.</p>{/if}
          </div>
        </dd>
        {#if entry?.envVar}
          <dt>Variable</dt>
          <dd><code class="break-all">{entry.envVar}</code> <span class="text-fg-muted">takes precedence when set</span></dd>
        {/if}
      </DetailList>
      <!-- The reference's own words, which name values as they are written. -->
      {#each longer as text (text)}<p class="text-fg-muted max-w-[68ch] text-xs break-words">{documentation ? text.replace(LINK, "") : text}</p>{/each}
      {#if documentation}
        <div><Button variant="outline" size="sm" aria-label={`Read the documentation for ${item.title}`} onclick={() => openDocumentation(documentation)}>Read the documentation</Button></div>
      {/if}
    </div>
  {/if}
  {#if !inline && entries}
    <div class={cn("bg-sunken rounded-control p-3", about && "mt-3")}>
      {#if concealEditor}
        <HiddenCredential shown={MASK} onreveal={() => (revealed = place)} />
      {:else}
        <ComplexValue {kind} value={shownValue} label={item.title} draftKey={place} disabled={!changeable} secretKeys={revealed === place ? [] : credentials} onchange={(value) => onchange(item, value)} />
      {/if}
    </div>
    {#if joined}<p class="text-fg-muted mt-2 text-xs">Entries in other files apply as well.</p>{/if}
  {/if}
{/snippet}

{#snippet source()}{inherited}{/snippet}

<div data-setting={item.key}>
  <Row
    title={item.title}
    description={item.description}
    muted={item.state === "overridden" || item.state === "ignored"}
    titleAside={inherited ? source : undefined}
    meta={flagged ? states : undefined}
    {control}
    menu={more}
    below={about || (!inline && entries) ? below : undefined}
  />
</div>
