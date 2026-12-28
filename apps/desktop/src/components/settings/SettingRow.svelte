<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import { toast } from "svelte-sonner";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import ComplexValue from "@/components/value/ComplexValue.svelte";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { editorKind, isInline, summarise } from "@/components/value/describe";
  import {
    Button,
    Chip,
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
    Notice,
    Row,
    ScopeStack,
    scopeMeta,
  } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { type ConfigScope, type FileRef, type JsonValue, backend } from "@/lib/ipc";
  import { session } from "@/stores/session.svelte";
  import type { ScopeView, SettingItem } from "./model";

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
  const kind = $derived(editorKind(entry?.value, entry?.understood ?? false));
  const inline = $derived(isInline(kind));
  const defaultValue = $derived(entry?.value?.default ?? undefined);
  // What applies when this scope does not set the value.
  const fallback = $derived(item.effective !== undefined ? item.effective : defaultValue);
  const shownValue = $derived(scope === "effective" ? item.effective : item.here);
  const allowedHere = $derived(scope === "effective" || !entry || entry.scopes.length === 0 || entry.scopes.includes(scope as ConfigScope));

  let expanded = $state(false);
  // The long description, shown under the row when asked for from its menu.
  let about = $state(false);
  let element = $state<HTMLElement | null>(null);

  $effect(() => {
    if (highlighted && element) {
      element.scrollIntoView({ block: "center" });
      if (!inline) expanded = true;
    }
  });

  const contributors = $derived([...new Set((item.resolution?.contributions ?? []).map((contribution) => contribution.scope))]);
  const ignoredScopes = $derived((item.resolution?.ignored ?? []).map((ignored) => ignored.scope));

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
</script>

{#snippet belowContent()}
    {#if about && item.longDescription}
      <p class="text-fg-muted max-w-[70ch] text-xs break-words">{item.longDescription}</p>
    {/if}
    {#if item.ignoredReason}
      <Notice tone="warning">{item.ignoredReason}</Notice>
    {/if}
    {#if item.needs}
      <p class="text-fg-muted text-xs">
        Has no effect while
        <a class="text-fg font-medium underline underline-offset-2" href={needsLink}>{item.needs.title}</a>
        {item.needs.condition} in these settings files.
      </p>
    {/if}
    {#if !inline && expanded}
      <div class="bg-sunken rounded-control mt-1 p-3">
        {#if concealEditor}
          <HiddenCredential shown={MASK} onreveal={() => (revealed = place)} />
        {:else}
          <ComplexValue
            {kind}
            value={shownValue}
            label={item.title}
            draftKey={place}
            disabled={!editable || !allowedHere || scope === "effective"}
            secretKeys={revealed === place ? [] : credentials}
            {suggestions}
            onchange={(value) => onchange(item, value)}
          />
        {/if}
        {#if details}<p class="text-fg-muted mt-2 max-w-[70ch] text-xs">{details}</p>{/if}
        {#if scope !== "effective" && item.state === "combined"}
          <p class="text-fg-muted mt-2 text-xs">Entries in other files apply as well. Choose "what applies now" to see the combined list.</p>
        {/if}
      </div>
    {/if}
{/snippet}

<div bind:this={element} class={cn("transition-colors duration-700", highlighted && "bg-brand-subtle")} data-setting={item.key}>
  <Row
    title={item.title}
    description={item.description}
    muted={item.state === "overridden" || item.state === "ignored"}
    below={(about && item.longDescription) || item.ignoredReason || item.needs || (!inline && expanded) ? belowContent : undefined}
  >
    {#snippet leading()}
      <ScopeStack {contributors} winner={item.resolution?.winner ?? null} ignored={ignoredScopes} combined={item.resolution?.merge === "concat"} />
    {/snippet}

    {#snippet meta()}
      <code class="text-fg-subtle text-xs">{item.key}</code>
      {#if item.state === "default"}
        <Chip>{defaultValue !== undefined ? `Default: ${summarise(defaultValue)}` : "Not set"}</Chip>
      {:else if item.state === "inherited" && item.resolution?.winner}
        <Chip title={`In effect from the ${scopeMeta[item.resolution.winner].label.toLowerCase()} settings`}>
          From {scopeMeta[item.resolution.winner].label}{inline ? `: ${fallbackHidden ? "••••" : summarise(item.effective)}` : ""}
        </Chip>
      {:else if item.state === "inherited"}
        <Chip>Set in other files</Chip>
      {:else if item.state === "overridden" && item.resolution?.winner}
        <Chip tone="warning" title="A higher-precedence file sets this too, so the value here is not used">
          Overridden by {scopeMeta[item.resolution.winner].label}
        </Chip>
      {:else if item.state === "combined"}
        <Chip tone="info" title="Lists from every file are joined together">Combined from {contributors.length} files</Chip>
      {:else if item.state === "ignored"}
        <Chip tone="warning">Ignored here</Chip>
      {/if}
      {#if scope === "effective" && item.resolution?.winner}
        <Chip class={scopeMeta[item.resolution.winner].text}>{scopeMeta[item.resolution.winner].label}</Chip>
      {/if}
      {#if entry?.deprecated}<Chip tone="warning" title={entry.deprecated}>Deprecated</Chip>{/if}
      {#if entry?.status === "experimental"}<Chip tone="info">Experimental</Chip>{/if}
      {#if entry && !allowedHere}
        <Chip tone="warning" title="Claude Code only honours this key in the files listed">
          Only works in {entry.scopes.map((allowed) => scopeMeta[allowed].label.toLowerCase()).join(" or ")} settings
        </Chip>
      {/if}
      {#if entry?.envVar}<Chip mono title="This environment variable takes precedence when set">{entry.envVar}</Chip>{/if}
    {/snippet}

    {#snippet control()}
      {#if inline && concealed}
        <span class="text-fg-muted">{MASK}</span>
        <Button variant="outline" size="sm" aria-label={`Show ${item.title}, including the credential`} onclick={() => (revealed = place)}>Show</Button>
      {:else if inline}
        {#if editable && allowedHere}
          <InlineValue {kind} spec={entry?.value} value={item.here} fallback={fallbackHidden && typeof fallback === "string" ? MASK : fallback} label={item.title} onchange={(value) => onchange(item, value)} />
        {:else}
          {const text = $derived(shownValue === undefined ? fallbackText : summarise(shownValue))}
          <span class="text-fg-muted max-w-56 truncate tabular-nums" title={text}>{text}</span>
        {/if}
      {:else}
        <Button variant="outline" size="sm" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
          {shownValue === undefined ? (scope === "effective" || !editable ? "Not set" : "Add") : concealed && typeof shownValue === "string" ? MASK : summarise(shownValue)}
          <ChevronDown class={cn("transition-transform", expanded && "rotate-180")} />
        </Button>
      {/if}
      <DropdownMenu>
        <DropdownMenuTrigger>
          {#snippet child({ props })}
            <Button {...props} variant="ghost" size="icon-sm" aria-label={`More actions for ${item.title}`}><Ellipsis /></Button>
          {/snippet}
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" class="w-60">
          {#if item.longDescription}
            <DropdownMenuItem onSelect={() => (about = !about)}>{about ? "Hide the full description" : "Show the full description"}</DropdownMenuItem>
          {/if}
          <DropdownMenuItem onSelect={() => void navigator.clipboard.writeText(item.key).catch(() => toast.error("The key could not be copied."))}>Copy the key</DropdownMenuItem>
          {#if entry?.docUrl}
            {const url = $derived(entry.docUrl)}
            <DropdownMenuItem onSelect={() => void backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: url }))}>
              Open the documentation <ExternalLink class="ml-auto" />
            </DropdownMenuItem>
          {/if}
          {#if editable && item.here !== undefined}
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive" onSelect={() => onchange(item, undefined)}>
              Remove from {scope === "effective" ? "this file" : `${scopeMeta[scope as ConfigScope].label.toLowerCase()} settings`}
            </DropdownMenuItem>
          {/if}
        </DropdownMenuContent>
      </DropdownMenu>
    {/snippet}

  </Row>
</div>
