<script lang="ts">
  import { onMount } from "svelte";
  import PanelBottom from "@lucide/svelte/icons/panel-bottom";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plus from "@lucide/svelte/icons/plus";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import ChangedOnDisk from "@/components/ChangedOnDisk.svelte";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import ScopePicker, { scopeFromQuery } from "@/components/ScopePicker.svelte";
  import { layerFor } from "@/components/settings/model";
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
    Switch,
    Textarea,
    scopeMeta,
  } from "@/design-system";
  import type { JsonValue } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { COMMAND, type Draft, SETTING, commandOf, draftFrom, editsFor, isRecord, problemWith, shapeFrom } from "./model";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const overview = useCommand("settings_overview", () => ({ environment: session.environment, projectRoot: project?.path ?? null }), {
    enabled: () => !projects.isPending,
  });
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting"] }), { staleTime: 5 * 60_000 });
  const shape = $derived(shapeFrom(registry.data?.entries ?? []));
  // The form needs the command field; without it nothing valid could be written.
  const formReady = $derived(!registry.error && shape.fields.some((field) => field.key === COMMAND));
  const known = $derived(registry.data?.entries.some((entry) => entry.name === SETTING) ?? true);

  const scope = $derived(scopeFromQuery(router.location.query.scope, project !== undefined, ["user", "project", "local", "managed", "effective"]));
  const layer = $derived(overview.data ? layerFor(overview.data, scope) : undefined);
  const editable = $derived(scope !== "effective" && scope !== "managed" && (layer?.writable ?? false) && !layer?.parseProblem);
  const merged = $derived(isRecord(overview.data?.effective.merged) ? overview.data.effective.merged : {});
  const resolution = $derived(overview.data?.effective.resolutions.find((item) => item.key === SETTING));

  /** The status line the chosen level holds, or the one in effect. */
  const value = $derived.by((): JsonValue | undefined => {
    if (scope === "effective") return merged[SETTING];
    if (scope === "managed") return resolution?.contributions.filter((item) => item.scope === "managed").at(-1)?.value;
    return isRecord(layer?.value) ? layer.value[SETTING] : undefined;
  });
  const command = $derived(commandOf(value));
  const winner = $derived(resolution?.winner ?? resolution?.contributions.at(-1)?.scope ?? null);

  // What runs is free text and can hold a credential, so how it is shown,
  // and whether it deserves a warning, is the backend's judgement.
  const assessed = useCommand("hooks_assess", () => ({ commands: command ? [command] : [] }), { enabled: () => command !== null, keepPrevious: true });
  const assessment = $derived(assessed.data?.find((item) => item.command === command) ?? null);

  // Other fields of the setting, shown as they are stored.
  const extras = $derived(
    isRecord(value)
      ? shape.fields
          .filter((field) => field.key !== COMMAND && value[field.key] !== undefined && value[field.key] !== false)
          .map((field) => `${field.label}: ${field.kind === "boolean" ? "on" : String(value[field.key])}`)
      : [],
  );

  // Claude Code skips the status line in some situations. Say so where it applies.
  const hooksOff = $derived(merged.disableAllHooks === true);
  const hooksOffByOrganisation = $derived(
    overview.data?.effective.resolutions.find((item) => item.key === "disableAllHooks")?.contributions.some((item) => item.scope === "managed" && item.value === true) ??
      false,
  );
  const managedOnly = $derived(merged.allowManagedHooksOnly === true);

  async function turnOff() {
    if (!layer) return;
    await changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "remove", path: [SETTING] }] } },
      { feature: "statusline", summary: `Turned off the status line at the ${scopeMeta[layer.scope].label.toLowerCase()} level` },
    );
  }

  // The form.
  let dialogOpen = $state(false);
  let draft = $state<Draft>({});
  const problem = $derived(problemWith(draft, shape));
  const draftCommand = $derived(typeof draft[COMMAND] === "string" ? draft[COMMAND].trim() : "");
  // The warning follows what is typed, without asking the backend at every key.
  let settled = $state("");
  $effect(() => {
    const next = draftCommand;
    const timer = setTimeout(() => (settled = next), 300);
    return () => clearTimeout(timer);
  });
  const draftAssessed = useCommand("hooks_assess", () => ({ commands: [settled] }), { enabled: () => dialogOpen && settled !== "", keepPrevious: true });
  const draftWarning = $derived(settled !== "" && draftCommand !== "" ? (draftAssessed.data?.find((item) => item.command === settled)?.warning ?? null) : null);

  let opened = $state("");
  const form = { dirty: () => dialogOpen && JSON.stringify(draft) !== opened, label: () => "the status line you were writing", discard: () => (dialogOpen = false) };
  onMount(() => drafts.guard(form));
  // Escape or a click beside the dialog is easy to do by accident.
  async function close() {
    if (await drafts.confirmClose(form)) dialogOpen = false;
  }

  // What the form was opened from. The files are read again while it is open.
  let openedValue = $state.raw<JsonValue | undefined>(undefined);
  let submitting = $state(false);
  const changedOnDisk = $derived(dialogOpen && !submitting && JSON.stringify(value) !== JSON.stringify(openedValue));
  /** Keeps what was typed; the fields left alone take the new values. */
  function keepMine() {
    const now = draftFrom(value, shape);
    if (isRecord(value)) {
      const was = draftFrom(openedValue, shape);
      for (const key of Object.keys(now)) if (draft[key] === was[key]) draft[key] = now[key]!;
    }
    openedValue = value;
    opened = JSON.stringify(now);
  }

  // A stored command that holds a credential is shown in the form only on request.
  let revealed = $state(false);
  const hidden = $derived(!revealed && command !== null && draft[COMMAND] === command && assessment?.shown !== command);

  function openForm() {
    revealed = false;
    openedValue = value;
    draft = draftFrom(value, shape);
    opened = JSON.stringify(draft);
    settled = draftCommand;
    dialogOpen = true;
  }

  async function save() {
    if (!layer || problem || !formReady || changedOnDisk) return;
    const edits = editsFor(value, draft, shape);
    if (edits.length === 0) {
      dialogOpen = false;
      return;
    }
    submitting = true;
    const saved = await changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits } },
      {
        feature: "statusline",
        summary: command ? "Changed the status line" : "Set up a status line",
        review: true,
        confirmLabel: "Save status line",
      },
    );
    if (saved) dialogOpen = false;
    submitting = false;
  }

  const levelName = $derived(scope === "effective" ? "" : scopeMeta[scope].label.toLowerCase());
</script>

<Page
  title="Status line"
  description="A line of your own under Claude Code's prompt, such as the model, the folder or what the session has cost so far. A command you choose prints it. ClaudeCodeToys never runs that command."
>
  {#snippet actions()}
    {#if editable && !command}<Button onclick={openForm} disabled={!formReady}><Plus /> Set up a status line</Button>{/if}
  {/snippet}
  {#snippet toolbar()}
    <ScopePicker value={scope} hasProject={project !== undefined} />
  {/snippet}

  {#if overview.isPending || registry.isPending}
    <LoadingRows rows={3} label="Loading the status line" />
  {:else if overview.error}
    <ErrorState message={overview.error.message} detail={overview.error.detail} onretry={() => overview.refetch()} />
  {:else}
    {#if registry.error}
      <Notice tone="warning" title="The setting's fields could not be loaded">
        What is set is still shown, but it cannot be changed here until they load.
        <Button variant="outline" size="sm" class="ml-2" onclick={() => registry.refetch()}>Try again</Button>
      </Notice>
    {:else if !known}
      <Notice tone="warning" title="This version of Claude Code does not list a status line setting">It is shown as it is stored, but it may have no effect.</Notice>
    {/if}
    {#if hooksOff}
      <Notice tone="warning" title="The status line is turned off">
        {hooksOffByOrganisation
          ? "Your organisation has turned hooks off, and with them every custom status line."
          : "Hooks are turned off (\"disableAllHooks\"), which also hides your status line. Only one set by your organisation can still show. Turn hooks back on from the Hooks page."}
      </Notice>
    {:else if managedOnly}
      <Notice tone="info" title="Only your organisation's status line is shown">Your organisation allows only its own hooks, so Claude Code ignores a status line set anywhere else.</Notice>
    {/if}
    {#if scope === "managed"}
      <Notice tone="info" title="Managed settings are read-only">{layer?.exists ? "This level is set by your organisation." : "No managed settings are installed on this computer."}</Notice>
    {:else if scope !== "effective" && layer?.parseProblem}
      <Notice tone="danger" title="This settings file is not valid JSON">Fix it on the Claude settings page (JSON view) before changing the status line here.</Notice>
    {:else if scope !== "effective" && layer && !layer.writable}
      <Notice tone="info" title="Read-only">{layer.readOnlyReason ?? "This file cannot be changed here."}</Notice>
    {/if}

    {#if assessed.error}
      <Notice tone="warning" title="The command could not be shown">
        {assessed.error.message}
        <Button variant="outline" size="sm" class="ml-2" onclick={() => assessed.refetch()}>Try again</Button>
      </Notice>
    {/if}

    {#if command}
      <Section
        title={scope === "effective" ? "The status line in effect" : `Your status line at the ${levelName} level`}
        description={scope === "effective" ? "To change it, choose the level it comes from above." : undefined}
      >
        <div class="flex items-start gap-3 px-4 py-3">
          <div class="min-w-0 flex-1">
            <code class="text-fg block text-xs break-all whitespace-pre-wrap" data-testid="statusline-command">{assessment?.shown ?? "…"}</code>
            <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
              {#if scope === "effective" && winner}<Chip class={scopeMeta[winner].text} title={scopeMeta[winner].affects}>From {scopeMeta[winner].label.toLowerCase()} settings</Chip>{/if}
              {#each extras as extra (extra)}<Chip>{extra}</Chip>{/each}
              {#if scope !== "effective" && winner && winner !== scope}
                <Chip tone="warning" title="A status line set at a level that takes precedence is used instead">Replaced by the {scopeMeta[winner].label.toLowerCase()} level</Chip>
              {/if}
            </div>
            {#if assessment?.warning}
              <p class="text-danger-fg mt-2 flex items-start gap-1.5 text-xs">
                <TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                <span>{assessment.warning}</span>
              </p>
            {/if}
          </div>
          {#if editable}
            <div class="flex shrink-0 items-center gap-1">
              <Button variant="outline" size="sm" disabled={changes.busy || !formReady} onclick={openForm}><Pencil /> Change</Button>
              <Button variant="ghost" size="sm" disabled={changes.busy} onclick={turnOff}>Turn off</Button>
            </div>
          {/if}
        </div>
      </Section>
    {:else}
      <div class="bg-surface rounded-surface border-[length:var(--border-w)]">
        <EmptyState
          icon={PanelBottom}
          title={scope === "effective" ? "No custom status line" : `No status line at the ${levelName} level`}
          description={scope === "effective"
            ? "Claude Code shows its own information under the prompt. Choose a level above to add a line of your own."
            : "Add a command whose output Claude Code shows under the prompt while you work."}
        >
          {#snippet actions()}
            {#if editable}<Button onclick={openForm} disabled={!formReady}><Plus /> Set up a status line</Button>{/if}
          {/snippet}
        </EmptyState>
      </div>
    {/if}

    <Section title="How it works" plain>
      <div class="text-fg-muted flex max-w-[68ch] flex-col gap-2">
        <p>
          While a session is open, Claude Code runs the command and shows what it prints under the prompt. When a refresh interval is set, it also runs it again
          every that many seconds. The command gets a JSON text on its standard input with facts about the session, such as:
        </p>
        <ul class="flex flex-wrap gap-1.5" aria-label="Examples of what the command receives">
          {#each ["model.display_name", "workspace.current_dir", "cost.total_cost_usd", "context_window.used_percentage", "session_id", "version"] as name (name)}
            <li><Chip mono>{name}</Chip></li>
          {/each}
        </ul>
        <p>
          Whatever the command prints on its standard output becomes the status line. It usually reads the JSON with a small script or a tool such as jq and prints
          one short line. The command runs in a shell with your permissions, like a hook, so only use one you trust.
        </p>
        <p>
          Turning hooks off turns the status line off too, except one set by your organisation, and an organisation can allow only its own. Claude Code started
          in safe mode does the same. In a folder you have not trusted yet, Claude Code shows no custom status line at all.
        </p>
      </div>
    </Section>

    <Section title="Ready-made commands" plain>
      <Notice tone="info" title="None are offered here">
        A command that reads the JSON needs a shell and tools that differ between Windows, macOS, Linux and WSL, and a tool such as jq is not installed everywhere. A
        ready-made command that works on one computer could fail silently on another, so ClaudeCodeToys does not suggest one. Write your own, or ask Claude
        Code to write one for this computer.
      </Notice>
    </Section>
  {/if}
</Page>

<Dialog bind:open={() => dialogOpen, (open) => (open ? (dialogOpen = true) : void close())}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-lg">
    <form
      class="flex min-h-0 flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <DialogHeader>
        <DialogTitle>{command ? "Change the status line" : "Set up a status line"}</DialogTitle>
        <DialogDescription>It is saved to your {levelName} settings. You will see exactly what is written before it is saved.</DialogDescription>
      </DialogHeader>

      <!-- The room on the right is for a switch, whose area to press reaches past what is drawn. -->
      <div class="flex min-h-0 flex-col gap-4 overflow-y-auto pr-3">
        {#each shape.fields as field (field.key)}
          {const id = $derived(`statusline-${field.key}`)}
          {#if field.kind === "boolean"}
            <div class="flex items-start gap-3">
              <div class="min-w-0 flex-1">
                <Label for={id}>{field.label}</Label>
                {#if field.description}<p class="text-fg-muted mt-0.5 text-xs">{field.description}</p>{/if}
              </div>
              <Switch {id} bind:checked={() => draft[field.key] === true, (on) => (draft[field.key] = on)} />
            </div>
          {:else if field.key === COMMAND}
            <div class="flex flex-col gap-1.5">
              <Label for={id}>{field.label}</Label>
              {#if hidden}
                <HiddenCredential shown={assessment?.shown ?? "…"} onreveal={() => (revealed = true)} />
              {:else}
                <Textarea autocomplete="off"
                  {id}
                  bind:value={() => String(draft[field.key] ?? ""), (text) => (draft[field.key] = text)}
                  rows={3}
                  spellcheck={false}
                  class="font-mono text-xs"
                  placeholder="~/.claude/statusline.sh"
                />
              {/if}
              <p class="text-fg-muted text-xs">A command or the path of a script. It runs with your permissions, again and again while a session is open. Only use one you trust.</p>
              {#if draftWarning}
                <p class="text-danger-fg flex items-start gap-1.5 text-xs" role="alert">
                  <TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                  <span>{draftWarning}</span>
                </p>
              {/if}
            </div>
          {:else}
            <div class="flex flex-col gap-1.5">
              <Label for={id}>{field.label} (optional)</Label>
              {#if field.kind === "text"}
                <Input autocomplete="off" {id} bind:value={() => String(draft[field.key] ?? ""), (text) => (draft[field.key] = text)} spellcheck={false} class="font-mono text-xs" />
              {:else}
                <Input
                  {id}
                  type="number"
                  min={field.minimum ?? undefined}
                  step={field.kind === "integer" ? 1 : "any"}
                  bind:value={() => String(draft[field.key] ?? ""), (text) => (draft[field.key] = text === null || text === undefined ? "" : String(text))}
                  class="w-32 tabular-nums"
                />
              {/if}
              {#if field.description}<p class="text-fg-muted text-xs">{field.description}</p>{/if}
            </div>
          {/if}
        {/each}
        {#if changedOnDisk}
          <ChangedOnDisk current={value === undefined ? "" : JSON.stringify(value, null, 2)} onkeep={keepMine} onreload={openForm} />
        {/if}
        {#if problem && draftCommand !== ""}<Notice tone="warning">{problem}</Notice>{/if}
      </div>

      <DialogFooter>
        <Button type="button" variant="outline" onclick={() => (dialogOpen = false)}>Cancel</Button>
        <Button type="submit" disabled={problem !== null || changes.busy || changedOnDisk}>Review and save</Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>
