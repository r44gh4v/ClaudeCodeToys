<!--
  Edits one Markdown document: its documented frontmatter fields as a form,
  and the whole file as text. The text is the source of truth; a field
  change rewrites only that field's lines (done by the backend), so
  comments, unknown fields and the body stay exactly as they were.
-->
<script lang="ts">
  import BookmarkPlus from "@lucide/svelte/icons/bookmark-plus";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Copy from "@lucide/svelte/icons/copy";
  import Download from "@lucide/svelte/icons/download";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Lock from "@lucide/svelte/icons/lock";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import { onMount, tick, untrack } from "svelte";
  import { toast } from "svelte-sonner";
  import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    Button,
    Chip,
    CodeText,
    ErrorState,
    Input,
    Label,
    Row,
    RowMenu,
    type RowMenuItem,
    Section,
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    Switch,
    Textarea,
    scopeMeta,
  } from "@/design-system";
  import { isModeList, modeWord } from "@/components/value/describe";
  import ChangedOnDisk from "@/components/ChangedOnDisk.svelte";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import MiddleEllipsis from "@/components/MiddleEllipsis.svelte";
  import { ownerMeta } from "@/components/OwnerChip.svelte";
  import { cn } from "@/lib/cn";
  import { BackendError, type DocItem, type DocKind, type FieldSpec, type FileRef, type JsonValue, backend } from "@/lib/ipc";
  import { keepFocus } from "@/lib/focus-return";
  import { count } from "@/lib/format";
  import { saveTextFile } from "@/lib/native";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";
  import { drafts, sameText } from "@/stores/drafts.svelte";
  import { session } from "@/stores/session.svelte";
  import { placeWord, replacedBy } from "./model";
  import SkillFiles from "./SkillFiles.svelte";
  import SkillVisibility from "./SkillVisibility.svelte";

  interface Props {
    kind: DocKind;
    file: FileRef;
    /** The listed document; null while creating a new one. */
    item: DocItem | null;
    /** Starting text for a new document. */
    template?: string;
    /** The new document is a file brought from elsewhere. */
    imported?: boolean;
    fields: readonly FieldSpec[];
    /** What to call this kind of thing, e.g. "skill". */
    noun: string;
    projectRoot: string | null;
    /** Shows an imported file that the list holds. */
    onopen: (path: string) => void;
    onsaved: () => void;
    ondeleted: () => void;
    /** Offered when this kind of document can be copied under another name. */
    onduplicate?: () => void;
    /** Offered when this document can be given another name. */
    onrename?: () => void;
    /** Offered for an existing document: keep its text, as it is in the editor, as a template. */
    onsaveastemplate?: (text: string) => void;
  }

  let { kind, file, item, template = "", imported = false, fields, noun, projectRoot, onopen, onsaved, ondeleted, onduplicate, onrename, onsaveastemplate }: Props = $props();

  const isNew = $derived(item === null);
  const loaded = useCommand("config_read", () => file, { enabled: () => !isNew });
  const writable = $derived(isNew || (loaded.data?.writable ?? false));

  const savedText = $derived(isNew ? "" : (loaded.data?.text ?? ""));
  const key = $derived(`${file.environment}:${file.path}`);
  const draft = $derived(drafts.get(key));
  const text = $derived(draft?.text ?? (isNew ? template : savedText));
  const dirty = $derived(isNew ? text.trim() !== "" : draft !== undefined && !sameText(draft.text, savedText));
  const changed = $derived(!isNew && loaded.data !== undefined && dirty && draft !== undefined && !sameText(draft.base, savedText));
  // A document holding a credential is put on screen only when asked for. The
  // text behind stays the real one, so saving never writes the mask. Agreeing
  // counts for one file: the same path elsewhere is asked about again.
  let asked = $state<string | null>(null);
  // What the user typed or saved here themselves stays on screen, whatever it
  // holds. That is no agreement to see what another program writes into the file.
  let typed = $state<string | null>(null);
  let written = $state<string | null>(null);
  const revealed = $derived(asked === key);
  let textBox = $state<HTMLTextAreaElement | null>(null);
  let textBlock = $state<HTMLPreElement | null>(null);
  async function reveal() {
    asked = key;
    // The button is gone, so the focus moves to what it brought up.
    await tick();
    (textBox ?? textBlock)?.focus();
  }
  // The question about a changed file stands at the top, often far from the save bar.
  let changedNotice = $state<HTMLDivElement | null>(null);
  function review() {
    changedNotice?.scrollIntoView({ block: "center" });
    changedNotice?.focus({ preventScroll: true });
  }
  function edit(next: string) {
    // A new document is not on disk, so only the user changes what it holds.
    if (isNew) asked = key;
    typed = key;
    drafts.set(key, next, savedText, `the ${noun} "${displayName}"`);
  }
  // Text that now matches the file, saved by another program perhaps, is not unsaved.
  $effect(() => {
    if (!isNew && loaded.data && draft && sameText(draft.text, savedText)) drafts.delete(key);
  });
  // A document that is not on disk yet is unsaved even before anything is typed in it.
  const newGuard = {
    dirty: () => isNew && text.trim() !== "",
    label: () => `the new ${noun}`,
    discard: () => ondeleted(),
  };
  onMount(() => drafts.guard(newGuard));
  /** Gives up a document that was never saved, asking first. */
  async function cancel() {
    const target = key;
    if (!(await drafts.confirmClose(newGuard))) return;
    drafts.delete(target);
    ondeleted();
  }

  // The draft is checked by the backend: at once when the text first
  // arrives, then shortly after typing stops. Nothing is checked before the
  // file has loaded, or an empty draft would be reported as a faulty one.
  const ready = $derived(isNew || loaded.data !== undefined);
  let inspected = $state<string | null>(null);
  $effect(() => {
    const current = text;
    if (!ready) return;
    if (untrack(() => inspected) === null) {
      inspected = current;
      return;
    }
    const timer = setTimeout(() => (inspected = current), 250);
    return () => clearTimeout(timer);
  });
  const inspection = useCommand("docs_inspect", () => ({ kind, text: inspected ?? "" }), {
    enabled: () => inspected !== null,
    // The last result stays on screen while the next one is fetched, so the form does not blink while typing.
    keepPrevious: true,
  });
  const values = $derived((inspection.data?.frontmatter ?? {}) as Record<string, JsonValue>);
  const problems = $derived(inspection.data?.problems ?? []);
  const blocking = $derived(problems.filter((problem) => problem.level === "error"));
  // A new document can be a copy or an imported file, so it is checked before it
  // is shown: only an answer about its own text counts, and without one it stays
  // off the screen.
  const checked = $derived(inspected !== null && inspection.data !== undefined && !inspection.isPlaceholderData);
  const screening = $derived(isNew && !revealed && !checked);
  // The file holds a credential the user has not agreed to see.
  const unseen = $derived(!revealed && loaded.data?.holdsCredentials === true);
  const ownText = $derived(draft !== undefined ? typed === key : written !== null && sameText(savedText, written));
  const concealed = $derived(isNew ? !revealed && typeof inspection.data?.masked === "string" : unseen && !ownText);
  // "Compare" shows the file itself, so it is masked for as long as that is unseen.
  const onDisk = useCommand("docs_inspect", () => ({ kind, text: savedText }), { enabled: () => changed && unseen });

  let showAll = $state(false);
  // A document that cannot be changed shows what it says, as text: an empty, greyed box says nothing.
  const readOnly = $derived(!writable && loaded.data !== undefined);
  const primary = $derived(fields.filter((field) => field.primary));
  const setSecondary = $derived(fields.filter((field) => !field.primary && values[field.key] !== undefined));
  const folded = $derived(readOnly ? fields.filter((field) => values[field.key] !== undefined) : [...primary, ...setSecondary]);
  const shownFields = $derived(showAll ? fields : folded);

  /** The field that says how sessions start, whose values have plain names. */
  const isModeField = (field: FieldSpec) => isModeList(field.choices.map((value) => ({ value })));

  /** What a field of a document that cannot be changed holds, in words. */
  function fieldText(field: FieldSpec, value: JsonValue | undefined): string {
    if (value === undefined || value === null || value === "") return "Not set";
    if (field.shape === "boolean") return value === true || value === "true" || value === "yes" ? "On" : "Off";
    if (field.shape === "structured") return "Set. This field holds nested values: read it in the text below.";
    if (Array.isArray(value)) return value.map(String).join(", ");
    return isModeField(field) ? modeWord(String(value)) : String(value);
  }

  // Field changes are applied one after another, each to the text the one
  // before left, so typing fast loses nothing.
  let applying: Promise<void> = Promise.resolve();
  function setField(field: FieldSpec, value: JsonValue | undefined): Promise<void> {
    applying = applying.then(async () => {
      try {
        const result = await backend.call("frontmatter_apply", { text, edits: [{ key: field.key, value: value ?? null }] });
        edit(result.text);
        inspected = result.text;
      } catch (error) {
        toast.error(error instanceof BackendError ? error.message : "That field could not be changed.");
      }
    });
    return applying;
  }

  // What is being typed in a field. It is shown as typed: the file holds the
  // trimmed value, which would otherwise take a space away mid-sentence.
  let typing = $state<{ key: string; raw: string } | null>(null);
  const shown = (field: FieldSpec, saved: string) => (typing?.key === field.key ? typing.raw : saved);
  function type(field: FieldSpec, event: Event, apply: (raw: string) => void) {
    const input = event.currentTarget as HTMLInputElement | HTMLTextAreaElement;
    // A number half typed reads as nothing, which would remove the field.
    if (input.validity.badInput) return;
    typing = { key: field.key, raw: input.value };
    apply(input.value);
  }
  const done = () => (typing = null);

  function listText(value: JsonValue | undefined): string {
    if (Array.isArray(value)) return value.join(", ");
    return typeof value === "string" ? value : "";
  }

  function setList(field: FieldSpec, raw: string) {
    const parts = raw
      .split(",")
      .map((part) => part.trim())
      .filter(Boolean);
    if (parts.length === 0) return setField(field, undefined);
    // Keep the form the file already uses; glob lists are always lists.
    const asList = Array.isArray(values[field.key]) || field.key === "paths";
    return setField(field, asList ? parts : parts.join(", "));
  }

  async function save() {
    // The bar with the button goes once nothing is unsaved.
    const from = document.activeElement;
    await applying;
    if (changed) return;
    const target = key;
    const sent = text;
    written = sent;
    const saved = await changes.apply(
      { file, baseRevision: isNew ? null : (loaded.data?.revision ?? null), change: { kind: "replaceText", text: sent } },
      // A file from elsewhere is shown as the change it makes, like other imports.
      { feature: "documents", summary: isNew ? `Created the ${noun} "${displayName}"` : `Edited the ${noun} "${displayName}"`, review: isNew && imported, keepsText: true },
    );
    if (saved) {
      drafts.saved(target, sent);
      onsaved();
      keepFocus(from);
    }
  }

  function discard() {
    const from = document.activeElement;
    drafts.delete(key);
    keepFocus(from);
  }

  async function exportFile() {
    try {
      const exported = await backend.call("docs_export", { environment: session.environment, projectRoot, kind, source: file.path });
      const outcome = await saveTextFile(exported.name, exported.text);
      if (outcome.kind === "cancelled") return;
      const masked = exported.leftOut > 0 ? `${exported.leftOut} ${exported.leftOut === 1 ? "line looked" : "lines looked"} like a credential and ${exported.leftOut === 1 ? "was" : "were"} masked.` : undefined;
      const others = kind === "skill" ? "Only the main file is exported, not the other files in the skill's folder." : undefined;
      toast.success(outcome.kind === "saved" ? `Saved to ${outcome.path}` : `Downloaded ${exported.name}`, {
        description: [masked, others].filter(Boolean).join(" ") || undefined,
      });
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "That could not be exported.");
    }
  }

  let confirmingDelete = $state(false);
  async function remove() {
    confirmingDelete = false;
    const removed = await changes.apply(
      { file, baseRevision: loaded.data?.revision ?? null, change: { kind: "delete" } },
      { feature: "documents", summary: `Deleted the ${noun} "${displayName}"` },
    );
    if (removed) {
      drafts.delete(key);
      ondeleted();
    }
  }

  const displayName = $derived(item?.name ?? (typeof values.name === "string" && values.name ? values.name : (file.path.split(/[\\/]/).filter(Boolean).at(kind === "skill" ? -2 : -1) ?? "")));
  const UNSET = "\u0000unset";
  const textTitle = $derived(fields.length > 0 ? "The whole file" : "Contents");
  // Copying and renaming work on the saved file, so they wait for the draft.
  const finishFirst = $derived(dirty ? "Save first" : undefined);

  const showInFolder = () => void backend.call("reveal_path", file).catch(() => toast.error("The file could not be shown."));
  /** What is done seldom with a saved document. */
  const actions = $derived.by(() => {
    const items: RowMenuItem[] = [];
    if (writable && onrename) items.push({ label: "Rename", icon: Pencil, onselect: onrename, unavailable: finishFirst });
    if (onduplicate) items.push({ label: "Duplicate", icon: Copy, onselect: onduplicate, unavailable: finishFirst });
    if (onsaveastemplate && ready) items.push({ label: "Save as a template", icon: BookmarkPlus, onselect: () => onsaveastemplate(text) });
    if (ready) items.push({ label: "Export to a file", icon: Download, onselect: () => void exportFile(), unavailable: finishFirst });
    items.push({ label: "Show in the file manager", icon: FolderOpen, onselect: showInFolder });
    if (writable) items.push({ label: "Delete", icon: Trash2, onselect: () => (confirmingDelete = true), danger: true });
    return items;
  });
</script>

<div class="gap-section flex min-w-0 flex-col">
  <div class="flex flex-col gap-2">
    <div class="px-row-x flex items-start gap-3">
      <div class="min-w-0 flex-1">
        <h2 class="text-fg text-lg wrap-anywhere">{isNew ? `New ${noun}` : displayName}</h2>
        <div class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1">
          {#if item}
            <!-- One phrase says whose it is. A note on somebody else's thing says that and more. -->
            {const own = $derived(item.owner === "user" || item.owner === "project")}
            <span class="flex min-w-0 flex-wrap items-center gap-x-1.5">
              {#if own}
                <Chip title={scopeMeta[item.scope].affects}>{placeWord[item.scope]}</Chip>
              {:else}
                <Chip title={ownerMeta[item.owner].why} class="whitespace-normal">{item.note ?? ownerMeta[item.owner].label}</Chip>
              {/if}
              <span class="text-fg-subtle text-xs" aria-hidden="true">·</span>
              <span class="text-fg-muted text-xs tabular-nums" title="About four characters per token. An estimate.">
                about {count(inspection.data?.approxTokens ?? item.approxTokens)} tokens
              </span>
            </span>
            {#if own && item.note}<Chip class="whitespace-normal">{item.note}</Chip>{/if}
          {:else}
            <Chip tone="info">Not saved yet</Chip>
          {/if}
        </div>
        <MiddleEllipsis text={file.path} class="text-fg-subtle mt-1" />
      </div>
      {#if !isNew}<RowMenu label={`More for this ${noun}`} items={actions} boxed />{/if}
    </div>

    {#if item?.shadowedBy}
      <p class="px-row-x">
        <Chip tone="warning" class="items-baseline whitespace-normal">
          <span class="min-w-0 wrap-anywhere"><span class="font-medium">{replacedBy(item.kind, item.shadowedBy)}.</span> {item.shadowedBy.why}</span>
        </Chip>
      </p>
    {/if}
    {#if !writable && loaded.data}
      <p class="text-fg-muted px-row-x flex items-start gap-2 text-xs" role="status">
        <Lock class="size-icon-sm mt-0.5 shrink-0" />
        <span class="min-w-0 wrap-anywhere">
          <span class="text-fg font-medium">Read-only.</span>
          {loaded.data.readOnlyReason ?? (item ? ownerMeta[item.owner].why : "This file cannot be changed here.")}
          {#if onduplicate}Duplicate it to make a version of your own.{/if}
        </span>
      </p>
    {/if}
    {#if ready && !screening}
      {#each problems as problem (problem.message)}
        <p class="px-row-x" role={problem.level === "note" ? "status" : "alert"}>
          <Chip tone={problem.level === "error" ? "danger" : problem.level === "warning" ? "warning" : "info"} class="items-baseline whitespace-normal">
            <span class="min-w-0 wrap-anywhere"><CodeText text={problem.message} /></span>
          </Chip>
        </p>
      {/each}
    {/if}
  </div>

  {#if (!isNew && loaded.isPending) || (screening && !inspection.error)}
    <p class="text-fg-muted px-row-x" aria-busy="true">Reading the file…</p>
  {:else if loaded.error}
    <ErrorState message={loaded.error.message} detail={loaded.error.detail} onretry={() => loaded.refetch()} />
  {:else if screening && inspection.error}
    <ErrorState
      message="The text could not be checked for passwords or keys, so it is not shown yet."
      detail={inspection.error.detail ?? inspection.error.message}
      onretry={() => inspection.refetch()}
    />
  {:else}
    {#if changed && !concealed}
      <div bind:this={changedNotice} class="rounded-surface flex flex-col gap-3" role="group" aria-label="Changed on disk" tabindex="-1">
        <ChangedOnDisk current={unseen ? (onDisk.data?.masked ?? "…") : savedText} onkeep={() => drafts.rebase(key, savedText)} onreload={() => drafts.delete(key)} />
      </div>
    {/if}

    {#if item && item.imports.length > 0}
      <Section title="Imported files" count={item.imports.length}>
        {#each item.imports as imported, index (index)}
          <Row title={`@${imported.raw}`} mono>
            {#snippet meta()}<span class="text-fg-subtle text-xs" title={imported.resolved}>line {imported.line}</span>{/snippet}
            {#snippet status()}
              {#if imported.elsewhere}
                <Chip tone="warning" class="items-baseline whitespace-normal" title="This names another computer. Looking would sign you in there, so ClaudeCodeToys does not.">On another computer, not checked</Chip>
              {:else if imported.exists}
                <Chip tone="success">Found</Chip>
              {:else}
                <Chip tone="warning" title={`Looked for ${imported.resolved}`}>Not found</Chip>
              {/if}
            {/snippet}
            {#snippet control()}
              {#if imported.openable}
                <Button variant="outline" size="sm" aria-label={`Open ${imported.raw}`} onclick={() => onopen(imported.resolved)}>Open</Button>
              {/if}
            {/snippet}
          </Row>
        {/each}
      </Section>
    {/if}

    {#if !concealed && fields.length > 0 && inspection.data && blocking.every((problem) => !problem.message.includes("not valid YAML"))}
      <div class="bg-surface rounded-surface shadow-control @container border-[length:var(--border-w)]" data-rows>
        {#each shownFields as field (field.key)}
          {const value = $derived(values[field.key])}
          {const id = $derived(`field-${field.key}`)}
          {const wide = $derived(field.shape === "paragraph" || field.shape === "structured")}
          <div class={cn("px-row-x py-row-y grid gap-x-6 gap-y-2", wide ? "grid-cols-1" : "grid-cols-1 items-center @lg:grid-cols-[minmax(0,1fr)_minmax(0,16rem)]")}>
            <div class="min-w-0">
              {#if readOnly}
                <span class="text-fg font-medium">{field.label}</span>
              {:else}
                <Label for={id} class="text-fg font-medium">{field.label}{#if field.required}<span class="text-danger" aria-hidden="true"> *</span>{/if}</Label>
              {/if}
              <p class="text-fg-muted mt-0.75 text-xs">{field.help}</p>
            </div>
            <div class={cn("flex min-w-0 items-center", !(readOnly && wide) && "justify-end")} data-row-control={!readOnly && (field.shape === "boolean" || field.shape === "choice") ? "" : undefined}>
              {#if readOnly}
                <span data-field-value class={cn("min-w-0 wrap-anywhere", value === undefined ? "text-fg-subtle" : "text-fg", field.shape === "list" && "font-mono text-xs")}>{fieldText(field, value)}{#if isModeField(field) && typeof value === "string"}<code class="text-fg-subtle ml-2">{value}</code>{/if}</span>
              {:else if field.shape === "boolean"}
                <Switch {id} checked={value === true || value === "true" || value === "yes"} onCheckedChange={(checked) => setField(field, checked)} />
              {:else if field.shape === "choice"}
                <Select type="single" value={typeof value === "string" ? value : UNSET} onValueChange={(next) => setField(field, next === UNSET ? undefined : next)}>
                  <SelectTrigger {id} class="w-full">{typeof value === "string" ? (isModeField(field) ? modeWord(value) : value) : "Not set"}</SelectTrigger>
                  <SelectContent>
                    <SelectItem value={UNSET} label="Not set"><span class="text-fg-muted">Not set</span></SelectItem>
                    {#each field.choices as choice (choice)}
                      {#if isModeField(field)}
                        <SelectItem value={choice} label={modeWord(choice)}>{modeWord(choice)} <code class="text-fg-subtle text-xs">{choice}</code></SelectItem>
                      {:else}
                        <SelectItem value={choice} label={choice}>{choice}</SelectItem>
                      {/if}
                    {/each}
                  </SelectContent>
                </Select>
              {:else if field.shape === "number"}
                <Input
                  {id}
                  type="number"
                  class="w-32 text-right tabular-nums"
                  value={shown(field, typeof value === "number" ? String(value) : "")}
                  oninput={(event) => type(field, event, (raw) => void setField(field, raw.trim() === "" ? undefined : Number(raw)))}
                  onblur={done}
                />
              {:else if field.shape === "list"}
                <Input
                  {id}
                  class="w-full font-mono text-xs"
                  spellcheck={false}
                  placeholder="Comma separated"
                  value={shown(field, listText(value))}
                  oninput={(event) => type(field, event, (raw) => void setList(field, raw))}
                  onblur={done}
                />
              {:else if field.shape === "paragraph"}
                <Textarea
                  {id}
                  rows={2}
                  class="w-full"
                  value={shown(field, typeof value === "string" ? value : "")}
                  oninput={(event) => type(field, event, (raw) => void setField(field, raw.trim() || undefined))}
                  onblur={done}
                />
              {:else if field.shape === "structured"}
                <p class="text-fg-subtle w-full text-xs">{value === undefined ? "Not set." : "Set."} This field holds nested values: edit it in the text below.</p>
              {:else}
                <Input
                  {id}
                  class="w-full"
                  spellcheck={false}
                  list={field.choices.length > 0 ? `${id}-choices` : undefined}
                  value={shown(field, typeof value === "string" || typeof value === "number" ? String(value) : "")}
                  oninput={(event) => type(field, event, (raw) => void setField(field, raw.trim() || undefined))}
                  onblur={done}
                />
                {#if field.choices.length > 0}
                  <datalist id={`${id}-choices`}>{#each field.choices as choice (choice)}<option value={choice}></option>{/each}</datalist>
                {/if}
              {/if}
            </div>
          </div>
        {/each}
        {#if fields.length > folded.length}
          <div>
            <button
              type="button"
              class="px-row-x text-fg-muted hover:bg-hover hover:text-fg flex w-full items-center gap-2 rounded-b-[inherit] py-3 text-left font-medium -outline-offset-2"
              aria-expanded={showAll}
              onclick={() => (showAll = !showAll)}
            >
              <ChevronDown class={cn("size-icon-sm transition-transform", showAll && "rotate-180")} />
              {showAll ? "Show fewer fields" : `Show ${fields.length - folded.length} more ${fields.length - folded.length === 1 ? "field" : "fields"}`}
            </button>
          </div>
        {/if}
      </div>
    {/if}

    <!-- Waits for the check: the fields it brings would otherwise push this down, under a pointer or a focus already on it. -->
    {#if item && kind === "skill" && (inspection.data || inspection.error) && item.owner !== "plugin" && item.owner !== "managed"}
      <SkillVisibility skill={item.name} scope={item.scope} {projectRoot} />
    {/if}

    {#if concealed}
      <HiddenCredential shown={inspection.data?.masked ?? "…"} onreveal={reveal} />
    {:else if readOnly}
      <!-- Plain text, as long as it is: nothing here can be typed in. -->
      <section class="flex flex-col gap-3" aria-labelledby="document-text-title">
        <h3 id="document-text-title" class="text-fg px-row-x text-lg font-semibold">{textTitle}</h3>
        <pre bind:this={textBlock} class="bg-sunken text-fg rounded-surface px-row-x py-row-y font-mono text-xs leading-5 wrap-anywhere whitespace-pre-wrap" tabindex="-1">{text}</pre>
      </section>
    {:else}
      <div class="flex flex-col gap-3">
        <Label for="document-text" class="text-fg px-row-x text-lg font-semibold">{textTitle}</Label>
        <!-- The sheet's own ground: the shared fill of fields would make a page-wide grey slab in the dark. -->
        <Textarea
          id="document-text"
          bind:ref={textBox}
          class="bg-surface! rounded-surface px-row-x py-row-y min-h-72 font-mono text-xs leading-5"
          spellcheck={false}
          value={text}
          readonly={!writable}
          oninput={(event) => edit((event.currentTarget as HTMLTextAreaElement).value)}
        />
      </div>
    {/if}

    {#if item && kind === "skill"}
      <SkillFiles source={file.path} {projectRoot} />
    {/if}

    {#if writable && (isNew || dirty)}
      <!--
        Sticks to the very bottom of the page body: the negative offset and
        margin take up the body's bottom padding (py-6), which would otherwise
        leave a strip of the text box showing under the bar; the small side
        overhang covers the text box's focus ring. The line on top
        keeps the bar apart from the text it covers.
      -->
      <div class="bg-app border-line-subtle sticky -bottom-6 z-10 -mx-2 -mb-6 flex items-center justify-end gap-2 border-t ps-2 pe-[calc(var(--row-x)+var(--spacing)*2)] pt-3 pb-6" data-save-bar>
        {#if changed}
          <!-- Why Save is off, and the way to what has to be chosen first. -->
          <span class="ps-row-x mr-auto flex flex-wrap items-center gap-x-2">
            <Chip tone="warning" class="items-baseline whitespace-normal">Changed on disk since you opened it</Chip>
            <Button variant="ghost" size="sm" aria-label="Review the change on disk" onclick={review}>Review</Button>
          </span>
        {:else if dirty && !isNew}
          <span class="text-fg-muted ps-row-x mr-auto">Unsaved changes</span>
        {/if}
        {#if isNew}
          <Button variant="ghost" onclick={() => void cancel()}>Cancel</Button>
        {:else}
          <Button variant="ghost" onclick={discard}>Discard</Button>
        {/if}
        <Button disabled={!dirty || changed || changes.busy} onclick={save}>{isNew ? `Create ${noun}` : "Save"}</Button>
      </div>
    {/if}
  {/if}
</div>

<AlertDialog open={confirmingDelete} onOpenChange={(open) => (confirmingDelete = open)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Delete the {noun} "{displayName}"?</AlertDialogTitle>
      <AlertDialogDescription>
        The file is removed. A copy is kept in History, so you can restore it.
        {#if kind === "skill"}The skill's folder goes too, unless it holds other files: those are left where they are.{/if}
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep it</AlertDialogCancel>
      <AlertDialogAction onclick={remove}>Delete</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
