<script lang="ts">
  import { onMount } from "svelte";
  import { createQuery, keepPreviousData } from "@tanstack/svelte-query";
  import Copy from "@lucide/svelte/icons/copy";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plus from "@lucide/svelte/icons/plus";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Webhook from "@lucide/svelte/icons/webhook";
  import X from "@lucide/svelte/icons/x";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import ScopePicker, { scopeFromQuery } from "@/components/ScopePicker.svelte";
  import {
    Button,
    Chip,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    EmptyState,
    ErrorState,
    Input,
    Label,
    LoadingRows,
    Notice,
    Page,
    Section,
    Segmented,
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    Switch,
    Textarea,
    scopeMeta,
  } from "@/design-system";
  import { type BackendError, type CommandResult, type ConfigScope, type JsonValue, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { layerFor } from "@/components/settings/model";
  import HookExtras from "./HookExtras.svelte";
  import { type Handler, type HandlerKind, type HookDraft, appendHook, draftOf, isEditable, isRecord, locateHook, removeHook, replaceHook } from "./model";
  import { assessInBatches } from "./assess";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const overview = useCommand(
    "settings_overview",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending },
  );
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["hook-event"] }), { staleTime: 5 * 60_000 });
  const events = $derived(registry.data?.entries ?? []);

  const scope = $derived(scopeFromQuery(router.location.query.scope, project !== undefined, ["user", "project", "local", "managed", "effective"]));
  const layer = $derived(overview.data ? layerFor(overview.data, scope) : undefined);
  const editable = $derived(scope !== "effective" && scope !== "managed" && (layer?.writable ?? false) && !layer?.parseProblem);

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
    if (body === null) return "This hook is of a kind the app cannot describe. The JSON view on the Claude settings page shows it.";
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

  async function saveEvent(event: string, next: JsonValue[], what: string, confirmLabel?: string): Promise<boolean> {
    if (!layer) return false;
    return changes.apply(
      {
        file: layer.file,
        baseRevision: layer.revision ?? null,
        change: { kind: "jsonEdits", edits: [next.length === 0 ? { op: "remove", path: ["hooks", event] } : { op: "set", path: ["hooks", event], value: next }] },
      },
      // Adding or changing a hook is shown first. Removing one saves at once, with Undo.
      { feature: "hooks", summary: what, confirmLabel, review: confirmLabel !== undefined },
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

  const typeLabels = { command: "Shell command", prompt: "Prompt for Claude", http: "Web request" };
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
  const hidden = $derived(!revealed && stored !== null && newText === stored && assessmentFor(stored)?.shown !== stored);

  function openAdd() {
    editing = null;
    copiedFrom = null;
    newMatcher = "";
    newText = "";
    newTimeout = "";
    opened = formNow();
    dialogOpen = true;
  }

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

<Page
  title="Hooks"
  description="Commands that Claude Code runs automatically at points in a session, such as before a tool is used or when a session starts. ClaudeCodeToys never runs them itself."
>
  {#snippet actions()}
    {#if editable}<Button onclick={openAdd}><Plus /> Add hook</Button>{/if}
  {/snippet}
  {#snippet toolbar()}
    <ScopePicker value={scope} hasProject={project !== undefined} />
  {/snippet}

  {#if overview.isPending || registry.isPending}
    <LoadingRows rows={4} label="Loading hooks" />
  {:else if overview.error}
    <ErrorState message={overview.error.message} detail={overview.error.detail} onretry={() => overview.refetch()} />
  {:else}
    {#if registry.error}
      <Notice tone="warning" title="The list of hook events could not be loaded">
        Hooks are still shown, but the app cannot tell which event names Claude Code knows, and a new hook cannot be given an event until this loads.
        <Button variant="outline" size="sm" class="ml-2" onclick={() => registry.refetch()}>Try again</Button>
      </Notice>
    {/if}
    {#if assessed.error}
      <Notice tone="warning" title="The hook commands could not be shown">
        {assessed.error.message}
        <Button variant="outline" size="sm" class="ml-2" onclick={() => assessed.refetch()}>Try again</Button>
      </Notice>
    {/if}
    {#if editable}
      <div class="bg-surface rounded-surface shadow-raised flex items-center gap-4 border-[length:var(--border-w)] px-4 py-3">
        <div class="min-w-0 flex-1">
          <Label for="hooks-enabled" class="text-fg font-medium">Run hooks</Label>
          <p class="text-fg-muted mt-0.5 text-xs">Off stops every hook, and the custom status line, without deleting them. Hooks set by an organisation may still run.</p>
        </div>
        <Switch id="hooks-enabled" bind:checked={() => !disabledHere, (on) => void setDisabled(!on)} disabled={changes.busy} />
      </div>
    {/if}
    {#if allDisabled}
      <Notice tone="warning" title="Hooks are turned off">The setting "disableAllHooks" is on, so none of these run. Managed hooks may still run.</Notice>
    {/if}
    {#if scope === "managed"}
      <Notice tone="info" title="Managed hooks are read-only">{layer?.exists ? "These are set by your organisation." : "No managed settings are installed on this computer."}</Notice>
    {:else if scope !== "effective" && layer?.parseProblem}
      <Notice tone="danger" title="This settings file is not valid JSON">Fix it on the Claude settings page (JSON view) before changing hooks here.</Notice>
    {:else if scope !== "effective" && layer && !layer.writable}
      <Notice tone="info" title="Read-only">{layer.readOnlyReason ?? "This file cannot be changed here."}</Notice>
    {/if}

    <HookExtras
      projectRoot={project?.path ?? null}
      {scope}
      target={editable ? layer : undefined}
      canExport={scope !== "effective" && shown.length > 0}
    />

    {#if shown.length === 0}
      <div class="bg-surface rounded-surface border-[length:var(--border-w)]">
        <EmptyState
          icon={Webhook}
          title={scope === "effective" ? "No hooks in your settings files" : `No hooks at the ${scope} level`}
          description="A hook can format files after Claude edits them, block risky commands, or notify you when Claude needs input."
        >
          {#snippet actions()}
            {#if editable}<Button onclick={openAdd}><Plus /> Add hook</Button>{/if}
          {/snippet}
        </EmptyState>
      </div>
    {/if}

    {#each eventNames as event (event)}
      {const entry = $derived(events.find((candidate) => candidate.name === event))}
      <Section title={event} description={entry?.description || undefined}>
        {#snippet aside()}
          {#if !entry && !registry.error && !registry.isPending}<Chip tone="warning" title="Claude Code skips hooks for events it does not know. Check the spelling.">Unknown event</Chip>{/if}
        {/snippet}
        {#each shown.filter((hook) => hook.event === event) as hook (`${hook.path}-${hook.groupIndex}-${hook.handlerIndex}`)}
          {const warning = $derived(warningFor(hook.handler))}
          <div class="flex items-start gap-3 px-4 py-3">
            <div class="min-w-0 flex-1">
              <code class="text-fg block text-xs break-all whitespace-pre-wrap">{summary(hook.handler)}</code>
              <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                <Chip>{typeof hook.handler.type === "string" ? (typeLabels[hook.handler.type as keyof typeof typeLabels] ?? hook.handler.type) : "Unknown type"}</Chip>
                <Chip mono title="Which tools or situations this hook applies to">{hook.matcher === "" || hook.matcher === "*" ? "always" : `when ${hook.matcher}`}</Chip>
                {#if typeof hook.handler.timeout === "number"}<Chip>stops after {hook.handler.timeout}s</Chip>{/if}
                {#if scope === "effective"}<Chip class={scopeMeta[hook.scope].text}>{scopeMeta[hook.scope].label}</Chip>{/if}
              </div>
              {#if warning}
                <p class="text-danger-fg mt-2 flex items-start gap-1.5 text-xs">
                  <TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                  <span>{warning}</span>
                </p>
              {/if}
            </div>
            {#if editable}
              <div class="flex shrink-0 items-center">
                {#if isEditable(hook.handler)}
                  <Button variant="ghost" size="icon-sm" aria-label={`Change this ${event} hook`} title="Change" disabled={changes.busy} onclick={() => openWith(hook, "edit")}><Pencil /></Button>
                  <Button variant="ghost" size="icon-sm" aria-label={`Duplicate this ${event} hook`} title="Duplicate" disabled={changes.busy} onclick={() => openWith(hook, "duplicate")}><Copy /></Button>
                {/if}
                <Button variant="ghost" size="icon-sm" aria-label={`Remove this ${event} hook`} title="Remove" disabled={changes.busy} onclick={() => remove(hook)}><X /></Button>
              </div>
            {/if}
          </div>
        {/each}
      </Section>
    {/each}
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
          It is saved to your {scope} settings. You will see exactly what is written before it is saved.
        </DialogDescription>
      </DialogHeader>

      <div class="flex flex-col gap-1.5">
        <Label for="hook-event">When</Label>
        <Select type="single" value={newEvent} disabled={editing !== null} onValueChange={(value) => (newEvent = value)}>
          <SelectTrigger id="hook-event" class="w-full">{newEvent}</SelectTrigger>
          <SelectContent class="max-h-72">
            {#each events as event (event.name)}
              <SelectItem value={event.name} label={event.name}>{event.name}</SelectItem>
            {/each}
          </SelectContent>
        </Select>
        {#if editing}
          <p class="text-fg-muted text-xs">To use this hook at another point, duplicate it and choose the point there.</p>
        {:else if selectedEvent?.description}
          <p class="text-fg-muted text-xs">{selectedEvent.description}</p>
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
          <HiddenCredential shown={assessmentFor(stored)?.shown ?? "…"} onreveal={() => (revealed = true)} />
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
