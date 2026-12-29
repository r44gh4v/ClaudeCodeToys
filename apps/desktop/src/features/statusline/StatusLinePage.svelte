<script lang="ts">
  import { onMount, tick } from "svelte";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import BrokenFile from "@/components/BrokenFile.svelte";
  import ChangedOnDisk from "@/components/ChangedOnDisk.svelte";
  import HiddenCredential from "@/components/HiddenCredential.svelte";
  import LevelSentence, { scopeFromQuery } from "@/components/LevelSentence.svelte";
  import { brokenFiles, layerFor, organisationHasFile } from "@/components/settings/model";
  import ReadError from "@/components/settings/ReadError.svelte";
  import { fromWords, ownWords, winsWords } from "@/components/levels";
  import {
    Button,
    Chip,
    CodeText,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    Input,
    Label,
    LoadingRows,
    Notice,
    Page,
    Row,
    RowMenu,
    Section,
    Switch,
    Textarea,
  } from "@/design-system";
  import DocLink from "@/components/settings/DocLink.svelte";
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
  const docUrl = $derived(registry.data?.entries.find((entry) => entry.name === SETTING)?.docUrl);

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
  // Neither stops the organisation's own line, unless the organisation turned hooks off.
  const organisationLine = $derived(scope === "managed" || (scope === "effective" && winner === "managed"));
  const stopped = $derived(
    organisationLine ? (hooksOffByOrganisation ? "Off" : null) : hooksOff ? "Off" : managedOnly ? "Not used" : null,
  );
  // A file that cannot be read says nothing about a status line, so the page does not either.
  const unread = $derived(overview.data ? brokenFiles(overview.data, scope) : []);
  const unreadable = $derived(scope !== "effective" && unread.length > 0);

  let setUp = $state<HTMLElement | null>(null);

  async function turnOff() {
    if (!layer) return;
    await changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "remove", path: [SETTING] }] } },
      { feature: "statusline", summary: `Turned off the status line in ${ownWords(layer.scope, project?.name ?? null)}` },
    );
    // The row and its menu go with the setting: the focus goes to what replaced them.
    await tick();
    if (!document.activeElement || document.activeElement === document.body) setUp?.focus();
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
    // A command taken from the new version is another text, so it is asked about anew.
    const next = commandOf(value);
    if (next !== null && next !== filledFrom && draft[COMMAND] === next) {
      filledFrom = next;
      revealed = false;
    }
    openedValue = value;
    opened = JSON.stringify(now);
  }

  // A stored command that holds a credential is shown in the form only on request. Whether it
  // does is asked about the command the field was filled from, not about what is on disk now:
  // another program can change that while the field still holds the older one.
  let revealed = $state(false);
  let filledFrom = $state<string | null>(null);
  const filledAssessed = useCommand("hooks_assess", () => ({ commands: filledFrom ? [filledFrom] : [] }), { enabled: () => dialogOpen && filledFrom !== null });
  // Null until it is known, and masked until then.
  const filledShown = $derived(filledAssessed.data?.find((item) => item.command === filledFrom)?.shown ?? null);
  const hidden = $derived(!revealed && filledFrom !== null && draft[COMMAND] === filledFrom && filledShown !== filledFrom);
  // "Compare" prints the new version. Its command is masked unless it is the very one the
  // person asked to see: another program may have written a different one since.
  const newVersion = $derived.by(() => {
    if (value === undefined) return "";
    const asked = revealed && command === filledFrom;
    const printed = asked || !isRecord(value) || command === null ? value : { ...value, [COMMAND]: assessment?.shown ?? "…" };
    return JSON.stringify(printed, null, 2);
  });

  function openForm() {
    if (!formReady || changes.busy) return;
    revealed = false;
    openedValue = value;
    filledFrom = command;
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
        keepsText: true,
      },
    );
    if (saved) dialogOpen = false;
    submitting = false;
  }

  const savedTo = $derived(scope === "effective" ? "" : ownWords(scope, project?.name ?? null));

  const levelNote = $derived.by((): string | false | undefined => {
    if (scope === "effective") return undefined;
    if (scope === "managed") return overview.data && organisationHasFile(overview.data) ? undefined : "Read only. Your organisation has set nothing on this computer.";
    if (layer && !layer.writable && !layer.parseProblem) return `Read only. ${layer.readOnlyReason ?? "This file cannot be changed here."}`;
    return false;
  });

  const nothing = $derived(
    scope === "effective"
      ? unread.length > 0
        ? { title: "No custom status line in the files that can be read", text: undefined }
        : { title: "No custom status line", text: "Claude Code shows its own information under the prompt." }
      : scope === "managed"
        ? { title: "Your organisation sets no status line", text: "Claude Code uses what your own settings say." }
        : {
            title: "No status line set here",
            // Only where there is a button that does it.
            text: editable ? "Add a command whose output Claude Code shows under the prompt while you work." : undefined,
          },
  );
</script>

{#snippet openHooks()}
  <Button variant="outline" size="sm" href="#/hooks">Open Hooks</Button>
{/snippet}

<Page title="Status line" description="A line of your own under Claude Code's prompt, printed by a command you choose.">
  {#snippet level()}
    <LevelSentence value={scope} note={levelNote} />
  {/snippet}

  {#if overview.isPending || registry.isPending}
    <LoadingRows rows={1} label="Loading the status line" />
  {:else if overview.error}
    <ReadError title="The status line could not be read" error={overview.error} onretry={() => overview.refetch()} />
  {:else}
    {#if registry.error}
      <Notice tone="warning" title="The setting's fields could not be loaded">
        What is set is still shown, but it cannot be changed here until they load.
        <Button variant="outline" size="sm" class="ml-2" onclick={() => registry.refetch()}>Try again</Button>
      </Notice>
    {:else if !known}
      <div class="px-row-x text-xs">
        <Chip tone="warning">This version of Claude Code does not list a status line setting</Chip>
        <p class="text-fg-muted pl-3.75">It is shown as it is stored, but it may have no effect.</p>
      </div>
    {/if}
    {#if hooksOff}
      <Notice tone="warning" title="The status line is turned off" actions={hooksOffByOrganisation ? undefined : openHooks}>
        {hooksOffByOrganisation
          ? "Your organisation has turned hooks off, and with them every custom status line."
          : "Hooks are turned off (\"disableAllHooks\"), which also hides your status line. Only one set by your organisation can still show. Turn hooks back on from the Hooks page."}
      </Notice>
    {:else if managedOnly}
      <Notice tone="info" title="Only your organisation's status line is shown">Your organisation allows only its own hooks, so Claude Code ignores a status line set anywhere else.</Notice>
    {/if}
    <BrokenFile files={unread} unknown={unreadable} />

    {#if assessed.error}
      <Notice tone="warning" title="The command could not be shown">
        {assessed.error.message}
        <Button variant="outline" size="sm" class="ml-2" onclick={() => assessed.refetch()}>Try again</Button>
      </Notice>
    {/if}

    {#if unreadable}
      <!-- What is said above stands in for the line. -->
    {:else if command}
      <Section>
        <Row title="Command">
          {#snippet meta()}
            <code class="text-fg-muted block basis-full text-xs break-all whitespace-pre-wrap" data-testid="statusline-command">{assessment?.shown ?? "…"}</code>
            {#if stopped}<Chip tone="warning">{stopped}</Chip>{/if}
            {#if scope === "effective" && winner}<span class="text-fg-muted text-xs">{fromWords(winner, project?.name ?? null)}</span>{/if}
            {#each extras as extra (extra)}<Chip>{extra}</Chip>{/each}
            {#if scope !== "effective" && winner && winner !== scope}
              <Chip tone="warning" title="A status line in a file that takes precedence is used instead">{winsWords(winner, project?.name ?? null)}</Chip>
            {/if}
            {#if assessment?.warning}
              <p class="text-danger-fg flex basis-full items-start gap-1.5 text-xs">
                <TriangleAlert class="size-icon-sm mt-0.5 shrink-0" aria-hidden="true" />
                <span><CodeText text={assessment.warning} /></span>
              </p>
            {/if}
          {/snippet}
          {#snippet control()}
            {#if editable}<!-- Not `disabled`: it keeps the focus while the page reads or saves. -->
              <Button variant="outline" class="aria-disabled:pointer-events-none aria-disabled:opacity-50" aria-disabled={changes.busy || !formReady} onclick={openForm}>Change</Button>{/if}
          {/snippet}
          {#snippet menu()}
            {#if editable}
              <RowMenu label="More for the status line" items={[{ label: "Turn off", danger: true, unavailable: changes.busy ? "Another change is being saved." : undefined, onselect: turnOff }]} />
            {/if}
          {/snippet}
        </Row>
      </Section>
    {:else}
      <Section>
        <Row title={nothing.title} description={nothing.text}>
          {#snippet control()}
            {#if editable}<Button bind:ref={setUp} class="aria-disabled:pointer-events-none aria-disabled:opacity-50" onclick={openForm} aria-disabled={!formReady || changes.busy}>Set up a status line</Button>{/if}
          {/snippet}
        </Row>
      </Section>
    {/if}

    <!-- Closed until asked for: the page is about the one line that is set. -->
    <Section>
      <Row title="How it works">
        {#snippet details()}
          <div class="text-fg-muted flex max-w-[68ch] flex-col gap-3 text-xs">
            <p>
              While a session is open, Claude Code runs the command and shows what it prints under the prompt. When a refresh interval is set, it also runs it
              again every that many seconds. ClaudeCodeToys never runs it. The command gets a JSON text on its standard input with facts about the session, such
              as:
            </p>
            <ul class="flex flex-wrap gap-x-4 gap-y-1" aria-label="Examples of what the command receives">
              {#each ["model.display_name", "workspace.current_dir", "cost.total_cost_usd", "context_window.used_percentage", "session_id", "version"] as name (name)}
                <li><Chip mono>{name}</Chip></li>
              {/each}
            </ul>
            <p>
              Whatever the command prints on its standard output becomes the status line. It usually reads the JSON with a small script or a tool such as jq and
              prints one short line. The command runs in a shell with your permissions, like a hook, so only use one you trust.
            </p>
            <p>
              Turning hooks off turns the status line off too, except one set by your organisation, and an organisation can allow only its own. Claude Code
              started in safe mode does the same. In a folder you have not trusted yet, Claude Code shows no custom status line at all.
            </p>
            <p>No ready-made commands are offered, because one that works on this computer could fail silently on another. You can ask Claude Code to write one.</p>
            {#if docUrl}<div><DocLink url={docUrl} /></div>{/if}
          </div>
        {/snippet}
      </Row>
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
        <DialogDescription>It is saved to {savedTo}. You will see exactly what is written before it is saved.</DialogDescription>
      </DialogHeader>

      <!--
        The little room on both sides holds the focus ring. A switch's area to
        press reaches further than that, and is cut off rather than scrolled to.
      -->
      <div class="-mx-1 flex min-h-0 flex-col gap-4 overflow-x-hidden overflow-y-auto px-1">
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
                <HiddenCredential shown={filledShown ?? "…"} onreveal={() => (revealed = true)} />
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
                  <span><CodeText text={draftWarning} /></span>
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
          <ChangedOnDisk current={newVersion} onkeep={keepMine} onreload={openForm} />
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
