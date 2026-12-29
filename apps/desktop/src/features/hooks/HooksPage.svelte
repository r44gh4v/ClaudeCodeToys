<script lang="ts">
  import { onMount } from "svelte";
  import { createQuery, keepPreviousData } from "@tanstack/svelte-query";
  import Plus from "@lucide/svelte/icons/plus";
  import BrokenFile from "@/components/BrokenFile.svelte";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import LevelSentence, { scopeFromQuery } from "@/components/LevelSentence.svelte";
  import MiddleEllipsis from "@/components/MiddleEllipsis.svelte";
  import { fromWords, levelName } from "@/components/levels";
  import {
    Button,
    Chip,
    CodeText,
    DetailList,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    ErrorState,
    Input,
    Label,
    LoadingRows,
    Notice,
    Page,
    Row,
    RowMenu,
    type RowMenuItem,
    Section,
    Segmented,
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    Switch,
    Textarea,
    scopeSentence,
  } from "@/design-system";
  import { type BackendError, type CommandResult, type ConfigScope, type JsonValue, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { layerFor, brokenFiles, organisationHasFile } from "@/components/settings/model";
  import HookExtras from "./HookExtras.svelte";
  import ProvidedHooks from "./ProvidedHooks.svelte";
  import { type Handler, type HandlerKind, type HookDraft, appendHook, draftOf, hookTitle, isEditable, eventHint, isRecord, kindWord, locateHook, removeHook, replaceHook, typeLabels } from "./model";
  import { assessInBatches } from "./assess";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const overview = useCommand(
    "settings_overview",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending },
  );
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["hook-event"] }), { staleTime: 5 * 60_000 });
  // The hooks of plugins, skills and agents. Their section reads the same answer;
  // what is wrong with them is said at the top, where it is not missed.
  const listed = useCommand("hooks_list", () => ({ environment: session.environment, projectRoot: project?.path ?? null }));
  const events = $derived(registry.data?.entries ?? []);

  const scope = $derived(scopeFromQuery(router.location.query.scope, project !== undefined, ["user", "project", "local", "managed", "effective"]));
  const layer = $derived(overview.data ? layerFor(overview.data, scope) : undefined);
  // A file that does not parse says nothing about its hooks.
  const unread = $derived(overview.data ? brokenFiles(overview.data, scope) : []);
  const broken = $derived(scope !== "effective" && unread.length > 0);
  const editable = $derived(scope !== "effective" && scope !== "managed" && (layer?.writable ?? false) && !broken);

  interface ShownHook {
    event: string;
    scope: ConfigScope;
    /** The file it is in: a level can have several, as organisation settings do. */
    path: string;
    groupIndex: number;
    handlerIndex: number;
    matcher: string;
    handler: Handler;
  }

  function hooksOf(value: JsonValue | undefined): Record<string, JsonValue> {
    return isRecord(value) && isRecord(value.hooks) ? value.hooks : {};
  }

  const shown = $derived.by((): ShownHook[] => {
    if (!overview.data) return [];
    const layers = scope === "effective" ? overview.data.layers.filter((item) => item.exists && !item.parseProblem) : overview.data.layers.filter((item) => item.scope === scope);
    const result: ShownHook[] = [];
    for (const item of layers) {
      for (const [event, groups] of Object.entries(hooksOf(item.value))) {
        if (!Array.isArray(groups)) continue;
        groups.forEach((group, groupIndex) => {
          if (!isRecord(group) || !Array.isArray(group.hooks)) return;
          group.hooks.forEach((handler, handlerIndex) => {
            if (isRecord(handler)) {
              result.push({ event, scope: item.scope, path: item.file.path, groupIndex, handlerIndex, matcher: typeof group.matcher === "string" ? group.matcher : "", handler });
            }
          });
        });
      }
    }
    return result;
  });
  const eventNames = $derived([...new Set(shown.map((hook) => hook.event))]);
  const entryOf = (name: string) => events.find((candidate) => candidate.name === name);
  // The moment in plain words; an event nobody has a title for goes by its name.
  const eventTitle = (name: string) => entryOf(name)?.title ?? name;
  const allDisabled = $derived(isRecord(overview.data?.effective.merged) && overview.data.effective.merged.disableAllHooks === true);

  // What a hook runs is free text: a command, an address or a prompt. Any of
  // them can hold a credential, so how each may be shown is the backend's
  // judgement, as is whether a command deserves a warning.
  function bodyOf(handler: Handler): string | null {
    for (const key of ["command", "url", "prompt", "tool"]) {
      const value = handler[key];
      if (typeof value === "string" && value !== "") return value;
    }
    return null;
  }
  const texts = $derived([...new Set(shown.map((hook) => bodyOf(hook.handler)).filter((text): text is string => text !== null))]);
  const assessed = createQuery<CommandResult<"hooks_assess">, BackendError>(() => {
    const commands = texts;
    return {
      queryKey: ["hooks_assess", { commands }],
      queryFn: () => assessInBatches(commands, (batch) => backend.request("hooks_assess", { commands: batch })),
      enabled: commands.length > 0,
      placeholderData: keepPreviousData,
    };
  });
  const assessmentFor = (text: string | null) => assessed.data?.find((item) => item.command === text) ?? null;
  // Only what runs as a command can be dangerous to run.
  const warningFor = (handler: Handler) => (typeof handler.command === "string" ? (assessmentFor(handler.command)?.warning ?? null) : null);

  function summary(handler: Handler): string {
    const body = bodyOf(handler);
    if (body === null) return 'This hook is of a kind the app cannot describe. "Edit as text" on the Claude settings page shows it.';
    return assessmentFor(body)?.shown ?? "…";
  }

  // The switch that stops every hook, at the level being edited.
  const disabledHere = $derived(isRecord(layer?.value) && layer.value.disableAllHooks === true);
  async function setDisabled(disabled: boolean) {
    if (!layer) return;
    await changes.apply(
      {
        file: layer.file,
        baseRevision: layer.revision ?? null,
        change: { kind: "jsonEdits", edits: [disabled ? { op: "set", path: ["disableAllHooks"], value: true } : { op: "remove", path: ["disableAllHooks"] }] },
      },
      { feature: "hooks", summary: disabled ? "Turned all hooks off" : "Turned hooks back on" },
    );
  }

  /** The groups one event has at the level being edited. */
  function groupsOf(event: string): JsonValue[] {
    const groups = layer ? hooksOf(layer.value)[event] : undefined;
    return Array.isArray(groups) ? groups : [];
  }

  /** What saying yes to the review of a new or changed hook lets happen. */
  const questions: Record<HandlerKind, string> = {
    command: "Let a hook run this command by itself?",
    prompt: "Let a hook send this prompt by itself?",
    http: "Let a hook call this address by itself?",
  };

  async function saveEvent(event: string, next: JsonValue[], what: string, confirmLabel?: string): Promise<boolean> {
    if (!layer) return false;
    return changes.apply(
      {
        file: layer.file,
        baseRevision: layer.revision ?? null,
        change: { kind: "jsonEdits", edits: [next.length === 0 ? { op: "remove", path: ["hooks", event] } : { op: "set", path: ["hooks", event], value: next }] },
      },
      // Adding or changing a hook is shown first. Removing one saves at once, with Undo.
      { feature: "hooks", summary: what, confirmLabel, review: confirmLabel !== undefined, question: confirmLabel === undefined ? undefined : questions[newType], under: what, keepsText: confirmLabel !== undefined },
    );
  }

  const remove = (hook: ShownHook) => saveEvent(hook.event, removeHook(groupsOf(hook.event), hook), `Removed a ${hook.event} hook`);

  // One dialog adds a hook, changes one, or adds a copy of one.
  let dialogOpen = $state(false);
  /** The hook being changed; null while adding. */
  let editing = $state<ShownHook | null>(null);
  /** The handler a new hook is copied from, so that what the form does not show comes along. */
  let copiedFrom = $state<Handler | null>(null);
  let newEvent = $state("PreToolUse");
  let newMatcher = $state("");
  let newType = $state<HandlerKind>("command");
  let newText = $state("");
  // A number field hands back a number once something is typed, and text before that.
  let newTimeout = $state<string | number | null>("");
  const selectedEvent = $derived(events.find((event) => event.name === newEvent));
  const hint = $derived(eventHint(selectedEvent?.description, Boolean(selectedEvent?.title)));

  const limitOf = (handler: Handler) => (typeof handler.timeout === "number" ? handler.timeout : null);
  /** The quiet words beside a row's title: the time limit, and the level where several are shown. */
  function asideOf(hook: ShownHook): string {
    const limit = limitOf(hook.handler);
    return [limit === null ? null : `${limit} s limit`, scope === "effective" ? fromWords(hook.scope, project?.name ?? null) : null].filter(Boolean).join(" · ");
  }
  const bodyWord = (handler: Handler) => (handler.type === "http" ? "Address" : handler.type === "prompt" ? "Prompt" : "Command");
  // Which rows show their details.
  let expanded = $state<Record<string, boolean>>({});
  const textLabel = $derived(newType === "command" ? "Command to run" : newType === "prompt" ? "Prompt" : "Address to send to");
  const dialogTitle = $derived(editing ? "Change a hook" : copiedFrom ? "Duplicate a hook" : "Add a hook");

  /** The form as it was opened, to tell whether anything in it was changed. */
  let opened = $state("");
  const formNow = () => JSON.stringify([newEvent, newMatcher, newType, newText, String(newTimeout ?? "")]);
  const form = { dirty: () => dialogOpen && formNow() !== opened, label: () => "the hook you were writing", discard: () => (dialogOpen = false) };
  onMount(() => drafts.guard(form));
  // Escape or a click beside the dialog is easy to do by accident.
  async function close() {
    if (await drafts.confirmClose(form)) dialogOpen = false;
  }

  // The files are read again while the form is open, so the hook being
  // changed is looked for anew: another program may have moved or edited it.
  const target = $derived(editing ? locateHook(groupsOf(editing.event), editing) : null);
  let submitting = $state(false);
  const lost = $derived(editing !== null && target === null && !submitting);
  function addInstead() {
    copiedFrom = editing?.handler ?? null;
    editing = null;
  }

  // A stored text that holds a credential is shown in the form only on request.
  let revealed = $state(false);
  const source = $derived(editing?.handler ?? copiedFrom);
  const stored = $derived(source ? bodyOf(source) : null);
  // What was known of that text when the form opened. The page's own answers follow the files,
  // which another program can change while the form holds the older text.
  let openedShown = $state<string | null>(null);
  // Asked for the form itself where the page had no answer yet.
  const openedAssessed = useCommand("hooks_assess", () => ({ commands: stored ? [stored] : [] }), {
    enabled: () => dialogOpen && stored !== null && openedShown === null,
  });
  // Null until it is known, and masked until then.
  const storedShown = $derived(openedShown ?? openedAssessed.data?.find((item) => item.command === stored)?.shown ?? null);
  const hidden = $derived(!revealed && stored !== null && newText === stored && storedShown !== stored);

  function openAdd() {
    editing = null;
    copiedFrom = null;
    newMatcher = "";
    newText = "";
    newTimeout = "";
    opened = formNow();
    dialogOpen = true;
  }

  function menuItems(hook: ShownHook): RowMenuItem[] {
    return [
      ...(isEditable(hook.handler)
        ? [
            { label: "Change", onselect: () => openWith(hook, "edit") },
            { label: "Duplicate", onselect: () => openWith(hook, "duplicate") },
          ]
        : []),
      { label: "Remove", danger: true, onselect: () => void remove(hook) },
    ];
  }

  const turnedOff = 'The setting "disableAllHooks" is on, so none of these run. Managed hooks may still run.';
  // While they are off, the row below says what may still run.
  const runHooks = $derived("Off stops all hooks and the status line. Nothing is deleted." + (allDisabled ? "" : " Your organisation's hooks may still run."));

  // What a level that cannot be changed says under the sentence.
  const levelNote = $derived.by((): string | false | undefined => {
    if (scope === "effective") return "All your files together. Choose a level above to change a hook.";
    if (scope === "managed") return overview.data && organisationHasFile(overview.data) ? undefined : "Read only. Your organisation has set nothing on this computer.";
    if (layer && !layer.parseProblem && !layer.writable) return layer.readOnlyReason ?? "This file cannot be changed here.";
    return false;
  });

  function openWith(hook: ShownHook, mode: "edit" | "duplicate") {
    const draft = draftOf(hook.matcher, hook.handler);
    if (!draft) return;
    editing = mode === "edit" ? hook : null;
    copiedFrom = mode === "duplicate" ? hook.handler : null;
    newEvent = hook.event;
    newMatcher = draft.matcher;
    newType = draft.kind;
    newText = draft.text;
    newTimeout = draft.timeout === null ? "" : String(draft.timeout);
    opened = formNow();
    revealed = false;
    openedShown = assessmentFor(draft.text)?.shown ?? null;
    dialogOpen = true;
  }

  function draft(): HookDraft {
    const raw = String(newTimeout ?? "").trim();
    const timeout = Number(raw);
    return { matcher: newMatcher, kind: newType, text: newText, timeout: raw !== "" && Number.isFinite(timeout) && timeout > 0 ? timeout : null };
  }

  async function submit() {
    if (!layer || !newText.trim()) return;
    if (editing && !target) return;
    submitting = true;
    try {
      const saved =
        editing && target
          ? await saveEvent(editing.event, replaceHook(groupsOf(editing.event), target, draft()), `Changed a ${editing.event} hook`, "Save hook")
          : await saveEvent(newEvent, appendHook(groupsOf(newEvent), draft(), copiedFrom ?? undefined), `Added a ${newEvent} hook`, "Add hook");
      if (saved) dialogOpen = false;
    } finally {
      submitting = false;
    }
  }
</script>

<!-- Something about the hooks could not be read, with a way to read it again. -->
{#snippet problem(title: string, description: string | undefined, retry: () => void, lines: readonly string[] = [], word = "Try again")}
  {#snippet found()}
    {#each lines as line, index (index)}<span class="text-fg-muted block basis-full text-xs wrap-anywhere">{line}</span>{/each}
  {/snippet}
  {#snippet again()}<Button variant="outline" onclick={retry}>{word}</Button>{/snippet}
  <div role="alert">
    <Row {title} {description} meta={lines.length > 0 ? found : undefined} mark="warning" control={again} />
  </div>
{/snippet}

<Page title="Hooks" description="Commands Claude Code runs by itself at set moments.">
  {#snippet actions()}
    {#if editable}<Button onclick={openAdd}><Plus /> Add hook</Button>{/if}
    <HookExtras projectRoot={project?.path ?? null} {scope} target={editable ? layer : undefined} canExport={scope !== "effective" && shown.length > 0} />
  {/snippet}
  {#snippet level()}
    <LevelSentence value={scope} note={levelNote} />
  {/snippet}

  {#if overview.isPending || registry.isPending}
    <LoadingRows rows={4} label="Loading hooks" titled />
  {:else if overview.error}
    <ErrorState message={overview.error.message} detail={overview.error.detail} onretry={() => overview.refetch()} />
  {:else}
    <BrokenFile files={unread} unknown={broken} />
    {#if !broken && (editable || allDisabled)}
      <Section>
        {#if editable}
          <Row title="Run hooks" description={runHooks}>
            {#snippet control()}
              <span class="text-fg-muted text-xs" aria-hidden="true">{disabledHere ? "Off" : "On"}</span>
              <Switch aria-label="Run hooks" bind:checked={() => !disabledHere, (on) => void setDisabled(!on)} disabled={changes.busy} />
            {/snippet}
          </Row>
        {/if}
        {#if allDisabled}
          <div role="alert">
            <Row title="Hooks are turned off" description={turnedOff} mark="warning" />
          </div>
        {/if}
      </Section>
    {/if}

    {#if registry.error || assessed.error || listed.error || (listed.data?.problems.length ?? 0) > 0}
      <Section>
        {#if registry.error}
          {@render problem("The list of hook events could not be loaded", "Hooks are still shown, but a new hook cannot be given a moment until this loads.", () => registry.refetch())}
        {/if}
        {#if assessed.error}
          {@render problem("The hook commands could not be shown", assessed.error.message, () => assessed.refetch())}
        {/if}
        {#if listed.error}
          {@render problem("Hooks from plugins, skills and agents could not be listed", listed.error.message, () => listed.refetch())}
        {/if}
        {#if listed.data && listed.data.problems.length > 0}
          {@render problem("Some hooks are not written in a way Claude Code can use", undefined, () => listed.refetch(), listed.data.problems, "Check again")}
        {/if}
      </Section>
    {/if}

    {#if shown.length === 0 && !broken}
      <Section>
        <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">
          {scope === "managed" ? "Your organisation sets no hooks." : unread.length > 0 ? "No hooks in the files that can be read." : "No hooks yet."}
        </p>
      </Section>
    {/if}

    {#each eventNames as event (event)}
      {const entry = $derived(entryOf(event))}
      {const hooks = $derived(shown.filter((hook) => hook.event === event))}
      <!-- A heading of its own: the event's name stands under the title and the count. -->
      <div class="flex flex-col gap-3">
        <div class="px-row-x">
          <h2 class="text-fg flex flex-wrap items-baseline gap-x-2 text-lg">
            {eventTitle(event)}
            <span class="text-fg-subtle text-base font-normal tracking-normal tabular-nums">{hooks.length}</span>
            {#if !entry && !registry.error && !registry.isPending}<Chip tone="warning" title="Claude Code skips hooks for events it does not know. Check the spelling." class="self-center font-normal">Unknown event</Chip>{/if}
          </h2>
          {#if entry?.title}<p class="text-fg-subtle text-caption mt-0.5 wrap-anywhere"><code>{event}</code></p>{/if}
          <!-- A moment without a plain title is explained by what is known about it. -->
          {#if !entry?.title && entry?.description}<p class="text-fg-muted mt-0.5 max-w-[68ch] text-xs">{entry.description}</p>{/if}
        </div>
        <Section>
          {#each hooks as hook (`${hook.path}-${hook.groupIndex}-${hook.handlerIndex}`)}
            {const key = $derived(`${hook.path}-${event}-${hook.groupIndex}-${hook.handlerIndex}`)}
            {const warning = $derived(warningFor(hook.handler))}
            {const aside = $derived(asideOf(hook))}
            {#snippet quiet()}{aside}{/snippet}
            {#snippet facts()}
              <span class="-mt-0.75 block min-w-0 basis-full"><MiddleEllipsis text={summary(hook.handler)} class="text-fg-subtle" /></span>
              {#if warning}<span class="basis-full"><Chip tone="danger" class="whitespace-normal"><span><CodeText text={warning} /></span></Chip></span>{/if}
            {/snippet}
            {#snippet full()}
              <DetailList>
                <dt>{bodyWord(hook.handler)}</dt>
                <dd><code class="break-all whitespace-pre-wrap">{summary(hook.handler)}</code></dd>
                <dt>Only for</dt>
                <dd>{#if hook.matcher === "" || hook.matcher === "*"}Every time{:else}<code class="break-all">{hook.matcher}</code>{/if}</dd>
                <dt>Time limit</dt>
                <dd>{limitOf(hook.handler) === null ? "The usual one" : `${limitOf(hook.handler)} seconds`}</dd>
                <dt>Who has it</dt>
                <dd>{levelName(hook.scope, project?.name ?? null)}</dd>
              </DetailList>
            {/snippet}
            {#snippet more()}
              <RowMenu label={`Change, duplicate or remove this ${event} hook`} items={menuItems(hook)} disabled={changes.busy} />
            {/snippet}
            <Row
              title={hookTitle(kindWord(hook.handler.type), hook.matcher)}
              titleAside={aside ? quiet : undefined}
              meta={facts}
              menu={editable ? more : undefined}
              details={full}
              open={expanded[key] ?? false}
              onopenchange={(open) => (expanded[key] = open)}
            />
          {/each}
        </Section>
      </div>
    {/each}

    <ProvidedHooks projectRoot={project?.path ?? null} />
  {/if}
</Page>

<Dialog bind:open={() => dialogOpen, (open) => (open ? (dialogOpen = true) : void close())}>
  <DialogContent class="sm:max-w-lg">
    <form
      class="flex flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      <DialogHeader>
        <DialogTitle>{dialogTitle}</DialogTitle>
        <DialogDescription>
          It is saved for {scope === "effective" ? "you" : scopeSentence(scope, project?.name ?? null)}. You will see exactly what is written before it is saved.
        </DialogDescription>
      </DialogHeader>

      <div class="flex flex-col gap-1.5">
        <Label for="hook-event">When</Label>
        <Select type="single" value={newEvent} disabled={editing !== null} onValueChange={(value) => (newEvent = value)}>
          <SelectTrigger id="hook-event" class="w-full">
            <span class="truncate">{eventTitle(newEvent)}</span>
            {#if eventTitle(newEvent) !== newEvent}<code class="text-fg-muted text-caption mr-auto">{newEvent}</code>{/if}
          </SelectTrigger>
          <SelectContent class="max-h-72">
            {#each events as event (event.name)}
              <SelectItem value={event.name} label={event.title ?? event.name}>
                {event.title ?? event.name}
                {#if event.title}<code class="text-fg-muted text-caption self-center">{event.name}</code>{/if}
              </SelectItem>
            {/each}
          </SelectContent>
        </Select>
        {#if editing}
          <p class="text-fg-muted text-xs">To use this hook at another point, duplicate it and choose the point there.</p>
        {:else if hint}
          <p class="text-fg-muted text-xs">{hint}</p>
        {/if}
      </div>

      <div class="flex flex-col gap-1.5">
        <Label for="hook-matcher">Only for (optional)</Label>
        <Input autocomplete="off" id="hook-matcher" bind:value={newMatcher} placeholder="Edit|Write" spellcheck={false} class="font-mono text-xs" />
        <p class="text-fg-muted text-xs">For tool events, the tool names this applies to, separated by |. Leave empty to apply every time.</p>
      </div>

      <div class="flex flex-col gap-1.5">
        <Label>What runs</Label>
        <Segmented
          label="What runs"
          value={newType}
          options={[
            { value: "command", label: typeLabels.command },
            { value: "prompt", label: typeLabels.prompt },
            { value: "http", label: typeLabels.http },
          ]}
          onchange={(type) => (newType = type)}
        />
      </div>

      <div class="flex flex-col gap-1.5">
        <Label for="hook-text">{textLabel}</Label>
        {#if hidden}
          <HiddenCredential shown={storedShown ?? "…"} onreveal={() => (revealed = true)} />
        {:else}
          <Textarea autocomplete="off" id="hook-text" bind:value={newText} rows={3} spellcheck={false} class="font-mono text-xs" placeholder={newType === "command" ? "prettier --write ." : newType === "http" ? "https://example.com/hook" : ""} />
        {/if}
        {#if newType === "command"}
          <p class="text-fg-muted text-xs">This runs with your permissions every time the event happens. Only add commands you trust.</p>
        {/if}
      </div>

      <div class="flex flex-col gap-1.5">
        <Label for="hook-timeout">Stop after (seconds, optional)</Label>
        <Input id="hook-timeout" bind:value={newTimeout} type="number" min="1" class="w-32 tabular-nums" />
      </div>

      {#if lost}
        <Notice tone="warning" title="This hook changed on disk while you were editing">
          Another program changed or removed it, so your version cannot be saved over it.
          <Button type="button" variant="outline" size="sm" class="ml-2" onclick={addInstead}>Add mine as a new hook</Button>
        </Notice>
      {/if}

      <DialogFooter>
        <Button type="button" variant="outline" onclick={() => (dialogOpen = false)}>Cancel</Button>
        <Button type="submit" disabled={!newText.trim() || changes.busy || lost}>{editing ? "Review and save" : "Review and add"}</Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>
