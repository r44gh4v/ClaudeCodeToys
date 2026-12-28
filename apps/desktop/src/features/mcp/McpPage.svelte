<script lang="ts">
  import { onMount } from "svelte";
  import Activity from "@lucide/svelte/icons/activity";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plug from "@lucide/svelte/icons/plug";
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import Files from "@lucide/svelte/icons/copy";
  import RawFileEditor from "@/components/RawFileEditor.svelte";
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
    KeyValueList,
    Label,
    LoadingRows,
    Notice,
    Page,
    Section,
    Segmented,
    Textarea,
  } from "@/design-system";
  import { BackendError, type JsonValue, type McpCautionArgs, type McpScope, type McpServer, backend } from "@/lib/ipc";
  import { dateTime, relativeTime } from "@/lib/format";
  import { showHidden } from "@/lib/hidden";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useEnvironments, useProjects } from "@/stores/context.svelte";
  import { runner } from "@/stores/runner.svelte";
  import { session } from "@/stores/session.svelte";
  import CopyServerDialog from "./CopyServerDialog.svelte";
  import McpTransfer from "./McpTransfer.svelte";
  import SignIn from "./SignIn.svelte";
  import SignOut from "./SignOut.svelte";
  import { connectionChecks } from "./checks.svelte";
  import { approvalOf } from "./decide";
  import { canSignOut, explain, healthFor, healthLabels, howItStarts, placeName, signInFolder, startPlan, summary, unlisted } from "./health";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const query = $derived({ environment: session.environment, projectRoot: project?.path ?? null });
  const mcp = useCommand("mcp_list", () => query, { enabled: () => !projects.isPending });
  const settings = useCommand("settings_overview", () => query, { enabled: () => !projects.isPending });
  const localLayer = $derived(settings.data?.layers.find((layer) => layer.scope === "local"));

  const scopeLabels: Record<McpScope, { label: string; hint: string; tone: string }> = {
    user: { label: "Yours, everywhere", hint: "Stored by Claude Code for you. Loads in every project.", tone: "text-scope-user" },
    project: { label: "Shared with the project", hint: "In the project's .mcp.json, usually committed to version control.", tone: "text-scope-project" },
    local: { label: "Yours, this project", hint: "Stored by Claude Code for you. Loads only in this project.", tone: "text-scope-local" },
    managed: { label: "From your organisation", hint: "Deployed by an administrator.", tone: "text-scope-managed" },
  };

  function endpoint(server: McpServer): string {
    return showHidden(server.url ?? [server.command ?? "", ...server.args].join(" ").trim());
  }

  async function decide(server: McpServer, approve: boolean) {
    if (!localLayer) return;
    const [add, remove] = approve ? ["enabledMcpjsonServers", "disabledMcpjsonServers"] : ["disabledMcpjsonServers", "enabledMcpjsonServers"];
    const summary = `${approve ? "Approved" : "Rejected"} the project server "${server.name}"`;
    // Any level that lists it as turned off wins over an approval, so each is changed first.
    // Once one of those has been read and confirmed, the approval is not asked about again.
    let asked = false;
    for (const scope of approve ? approvalOf(server.rejectedIn).unreject.filter((place) => place !== "local") : []) {
      const layer = settings.data?.layers.find((item) => item.scope === scope);
      if (!layer) continue;
      const saved = await changes.apply(
        { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "arrayRemove", path: ["disabledMcpjsonServers"], value: server.name }] } },
        { feature: "mcp", summary, review: true, confirmLabel: "Turn back on" },
      );
      if (!saved) return;
      asked = true;
    }
    await changes.apply(
      {
        file: localLayer.file,
        baseRevision: localLayer.revision ?? null,
        change: {
          kind: "jsonEdits",
          edits: [
            { op: "arrayAdd", path: [add], value: server.name },
            { op: "arrayRemove", path: [remove], value: server.name },
          ],
        },
      },
      { feature: "mcp", summary, confirmedAlready: asked },
    );
  }

  /** Claude Code forgets its own choices for this project and asks again. */
  async function askAgain() {
    await runner.run("Forgetting the choices for this project's servers", ["mcp", "reset-project-choices"], { cwd: project?.path });
  }

  let copying = $state<McpServer | null>(null);

  let removing = $state<McpServer | null>(null);
  async function remove(server: McpServer) {
    removing = null;
    if (server.scope === "project") {
      const file = mcp.data?.projectFile;
      if (!file) return;
      await changes.apply(
        { file: file.file, baseRevision: file.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "remove", path: ["mcpServers", server.name] }] } },
        { feature: "mcp", summary: `Removed the MCP server "${server.name}"`, review: true, confirmLabel: "Remove server" },
      );
    } else {
      await runner.run(`Removing ${server.name}`, ["mcp", "remove", server.name, "-s", server.scope], { cwd: project?.path });
    }
  }

  // Add dialog.
  let dialogOpen = $state(false);
  let name = $state("");
  let target = $state<McpScope>("user");
  let kind = $state<"stdio" | "http">("stdio");
  let command = $state("");
  let argsText = $state("");
  let url = $state("");
  let pairs = $state<Record<string, string>>({});
  let problems = $state<string[]>([]);
  let checking = $state(false);
  let pairPending = $state(false);
  /** A command that failed: its dialog comes back once the output is closed. */
  let reopen = $state<(() => void) | null>(null);
  $effect(() => {
    if (runner.current !== null || !reopen) return;
    reopen();
    reopen = null;
  });
  // What has to be read before the next press goes ahead, for exactly the
  // server that was asked about: any change asks again.
  let cautioned = $state<{ about: string; texts: string[] }>({ about: "", texts: [] });
  async function readFirst(run: McpCautionArgs): Promise<boolean> {
    const about = JSON.stringify(run);
    if (cautioned.about === about) return false;
    const texts = await backend.call("mcp_cautions", run);
    cautioned = { about: texts.length > 0 ? about : "", texts };
    return texts.length > 0;
  }
  const addRun = (): McpCautionArgs => ({
    kind: "add",
    args: { name: name.trim(), scope: target, config: buildConfig(), environment: session.environment, projectRoot: project?.path ?? null },
  });
  const addCautions = $derived(dialogOpen && cautioned.about === JSON.stringify(addRun()) ? cautioned.texts : []);
  const unfinishedPair = "Press Add to include the name and value you typed, or clear those boxes.";

  const targets = $derived(
    (["user", "project", "local"] as const).map((scope) => ({
      value: scope,
      label: scope === "user" ? "Me, everywhere" : scope === "project" ? "Project (shared)" : "Me, this project",
      title: scopeLabels[scope].hint,
      disabled: scope !== "user" && !project,
    })),
  );

  function buildConfig(): JsonValue {
    if (kind === "http") {
      const config: Record<string, JsonValue> = { type: "http", url: url.trim() };
      if (Object.keys(pairs).length > 0) config.headers = { ...pairs };
      return config;
    }
    const config: Record<string, JsonValue> = { command: command.trim() };
    const args = argsText
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
    if (args.length > 0) config.args = args;
    if (Object.keys(pairs).length > 0) config.env = { ...pairs };
    return config;
  }

  /** Adds a server after the backend has checked it. */
  async function addServer(serverName: string, scope: McpScope, config: JsonValue): Promise<{ problems: string[]; added: boolean }> {
    const found = await backend.call("mcp_check", { name: serverName, scope, config, environment: session.environment, projectRoot: project?.path ?? null });
    if (found.length > 0) return { problems: found, added: false };


    let added: boolean;
    if (scope === "project") {
      const file = mcp.data?.projectFile;
      if (!file) return { problems: [], added: false };
      added = await changes.apply(
        { file: file.file, baseRevision: file.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "set", path: ["mcpServers", serverName], value: config }] } },
        { feature: "mcp", summary: `Added the MCP server "${serverName}"`, review: true, confirmLabel: "Add server" },
      );
    } else {
      dialogOpen = false;
      added = await runner.run(`Adding ${serverName}`, ["mcp", "add-json", serverName, JSON.stringify(config), "-s", scope], { cwd: project?.path });
    }
    return { problems: [], added };
  }

  async function add() {
    if (pairPending) {
      problems = [unfinishedPair];
      return;
    }
    const scope = target;
    let result: { problems: string[]; added: boolean };
    checking = true;
    try {
      if (await readFirst(addRun())) {
        problems = [];
        return;
      }
      result = await addServer(name.trim(), scope, buildConfig());
    } catch (error) {
      problems = [error instanceof BackendError ? error.message : "The server could not be added."];
      return;
    } finally {
      checking = false;
    }
    problems = result.problems;
    if (result.added) {
      dialogOpen = false;
      clearAdd();
    } else if (scope !== "project" && result.problems.length === 0) {
      reopen = () => (dialogOpen = true);
    }
  }

  function openDialog() {
    problems = [];
    if (!project && target !== "user") target = "user";
    dialogOpen = true;
  }

  // Change dialog. The page never holds a server's credentials: it names
  // what to add, replace or take away, and the backend applies that to the
  // stored entry.
  let editing = $state<McpServer | null>(null);
  let editCommand = $state("");
  let editArgs = $state("");
  let editUrl = $state("");
  let editSet = $state<Record<string, string>>({});
  let editRemove = $state<string[]>([]);
  let editProblem = $state<string | null>(null);
  let saving = $state(false);
  const editRemote = $derived(editing !== null && editing.transport !== "stdio");
  const editKeys = $derived(editing ? (editRemote ? editing.headerKeys : editing.envKeys) : []);
  const pairWord = $derived(editRemote ? "header" : "variable");
  const lines = (text: string) =>
    text
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);

  function openEdit(server: McpServer) {
    editCommand = server.command ?? "";
    editArgs = server.args.join("\n");
    editUrl = server.url ?? "";
    editSet = {};
    editRemove = [];
    editProblem = null;
    editing = server;
  }

  function editRequest(server: McpServer) {
    const args = lines(editArgs);
    return {
      environment: session.environment,
      projectRoot: project?.path ?? null,
      name: server.name,
      scope: server.scope,
      // Only what was changed is sent, so everything else stays as stored.
      command: !editRemote && editCommand.trim() !== (server.command ?? "") ? editCommand.trim() : null,
      args: !editRemote && args.join("\n") !== server.args.join("\n") ? args : null,
      url: editRemote && editUrl.trim() !== (server.url ?? "") ? editUrl.trim() : null,
      set: { ...editSet },
      remove: editRemove.filter((key) => !(key in editSet)),
    };
  }
  const editCautions = $derived(editing && cautioned.about === JSON.stringify({ kind: "edit", args: editRequest(editing) }) ? cautioned.texts : []);

  async function saveEdit() {
    const server = editing;
    if (!server) return;
    if (pairPending) {
      editProblem = unfinishedPair;
      return;
    }
    const request = editRequest(server);
    editProblem = null;
    saving = true;
    try {
      if (await readFirst({ kind: "edit", args: request })) return;
      if (server.scope === "project") {
        const change = await backend.call("mcp_plan_edit", request);
        const saved = await changes.apply(change, { feature: "mcp", summary: `Changed the MCP server "${server.name}"`, review: true, confirmLabel: "Save server" });
        if (saved) editing = null;
      } else {
        editing = null;
        const changed = await runner.start(`Changing ${server.name}`, `claude mcp remove ${server.name} -s ${server.scope}`, { cmd: "mcp_edit", args: request });
        // Opened again with what was typed, not from the stored server.
        if (!changed) reopen = () => (editing = server);
      }
    } catch (error) {
      editProblem = error instanceof BackendError ? error.message : "The server could not be changed.";
    } finally {
      saving = false;
    }
  }

  // An open form is unsaved input: leaving or closing the window asks first.
  function clearAdd() {
    name = "";
    command = "";
    argsText = "";
    url = "";
    pairs = {};
  }
  const addForm = {
    dirty: () => dialogOpen && (pairPending || [name, command, argsText, url].some((text) => text.trim() !== "") || Object.keys(pairs).length > 0),
    label: () => "the new MCP server",
    discard: () => {
      dialogOpen = false;
      clearAdd();
    },
  };
  const editForm = {
    dirty: () =>
      editing !== null &&
      (pairPending ||
        editCommand !== (editing.command ?? "") ||
        editArgs !== editing.args.join("\n") ||
        editUrl !== (editing.url ?? "") ||
        Object.keys(editSet).length + editRemove.length > 0),
    label: () => "the changes to an MCP server",
    discard: () => (editing = null),
  };
  onMount(() => {
    const stopAdd = drafts.guard(addForm);
    const stopEdit = drafts.guard(editForm);
    return () => {
      stopAdd();
      stopEdit();
    };
  });
  // Escape or a click beside a dialog is easy to do by accident.
  async function closeAdd() {
    if (await drafts.confirmClose(addForm)) dialogOpen = false;
  }
  async function closeEdit() {
    if (await drafts.confirmClose(editForm)) editing = null;
  }

  // Connection check. It starts local servers and contacts remote ones, so
  // the page says which before it runs, and runs only when asked.
  let confirmCheck = $state(false);
  const environments = useEnvironments();
  const environment = $derived(environments.data?.find((item) => item.id === session.environment));
  const place = $derived(placeName(environment));
  const checkRoot = $derived(project?.path ?? null);
  const report = $derived(connectionChecks.latest(session.environment, checkRoot));
  const checkRunning = $derived(connectionChecks.isRunning(session.environment, checkRoot));
  const checkError = $derived(connectionChecks.failure(session.environment, checkRoot));
  const plan = $derived(startPlan(mcp.data?.servers ?? []));
  const others = $derived(report && mcp.data ? unlisted(report, mcp.data.servers) : []);
  let showOutput = $state(false);

  function startCheck() {
    confirmCheck = false;
    showOutput = false;
    void connectionChecks.run(session.environment, checkRoot);
  }

  let showRaw = $state(false);
  // One argument per line; the line breaks cannot be written in an attribute.
  const argsPlaceholder = "-y\n@modelcontextprotocol/server-filesystem\n.";
</script>

<Page
  title="MCP servers"
  description="Servers that give Claude extra tools, such as access to GitHub or a database. Each can be yours alone or shared with a project."
>
  {#snippet actions()}
    <Button
      variant="outline"
      disabled={runner.busy || connectionChecks.running !== null || !mcp.data}
      title="Asks Claude Code to connect to each server and report the result. This starts the servers."
      onclick={() => (confirmCheck = true)}
    >
      {#if checkRunning}<LoaderCircle class="animate-spin" /> Checking…{:else}<Activity /> Check connections{/if}
    </Button>
    <McpTransfer projectRoot={project?.path ?? null} add={addServer} />
    <Button onclick={openDialog}><Plus /> Add server</Button>
  {/snippet}

  {#if mcp.isPending}
    <LoadingRows rows={4} label="Loading MCP servers" />
  {:else if mcp.error}
    <ErrorState message={mcp.error.message} detail={mcp.error.detail} onretry={() => mcp.refetch()} />
  {:else if mcp.data}
    {#each mcp.data.notes as note (note)}
      <Notice tone={note.includes("not valid JSON") ? "danger" : "info"}>{note}</Notice>
    {/each}
    {#if mcp.data.approvesAllProjectServers}
      <Notice tone="warning" title="Project servers start without asking">
        The setting "enableAllProjectMcpServers" is on, so every server a project defines starts automatically, including in projects you clone from others.
      </Notice>
    {/if}

    {#if checkRunning}
      <Notice tone="info" title="Checking connections">
        {#snippet actions()}
          <Button variant="outline" size="sm" onclick={() => void connectionChecks.cancel()}>Cancel check</Button>
        {/snippet}
        Claude Code is starting and contacting each server. This can take up to a minute.
      </Notice>
    {:else if checkError}
      <Notice tone="danger" title="The check could not be run">{checkError}</Notice>
    {/if}
    {#if report}
      <section aria-label="Connection check" class="bg-surface rounded-surface flex flex-col gap-2 border-[length:var(--border-w)] px-4 py-3">
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
          <span class="text-fg font-medium">Connections checked <time datetime={report.checkedAt} title={dateTime(report.checkedAt)}>{relativeTime(report.checkedAt)}</time></span>
          <span class="text-fg-muted">{summary(report)}</span>
          <Button variant="ghost" size="sm" class="ml-auto" aria-expanded={showOutput} onclick={() => (showOutput = !showOutput)}>
            {showOutput ? "Hide what Claude Code printed" : "Show what Claude Code printed"}
          </Button>
        </div>
        {#if report.timedOut}
          <p class="text-warning-fg text-xs">The check took too long and was stopped. Servers that had not answered by then show no result.</p>
        {:else if report.exitCode !== 0 && report.servers.length === 0}
          <p class="text-warning-fg text-xs">Claude Code could not finish the check. What it printed may say why.</p>
        {/if}
        {#if others.length > 0}
          <ul class="flex flex-col gap-1" aria-label="Other servers Claude Code checked">
            {#each others as other (other.name)}
              <li class="flex flex-wrap items-center gap-2 text-xs">
                <code class="text-fg">{other.name}</code>
                <Chip tone={healthLabels[other.health].tone}>{healthLabels[other.health].label}</Chip>
                <span class="text-fg-muted">Not listed above: it comes from a plugin or another place this page does not show.</span>
                {#if other.health === "needsAuth"}
                  <div class="w-full"><SignIn name={other.name} folder={null} {environment} /></div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
        {#if showOutput}
          <div class="bg-sunken rounded-control max-h-64 overflow-auto px-3 py-2 font-mono text-xs" role="log" aria-label="What Claude Code printed">
            <div class="text-fg-muted">$ {report.commandLine}</div>
            {#each report.output as line, index (index)}
              <div class={["min-h-[1lh] break-all whitespace-pre-wrap", line.error ? "text-danger-fg" : "text-fg"]}>{line.text}</div>
            {/each}
          </div>
        {/if}
      </section>
    {/if}

    {#if mcp.data.servers.length === 0}
      <div class="bg-surface rounded-surface border-[length:var(--border-w)]">
        <EmptyState icon={Plug} title="No MCP servers yet" description="Add one to give Claude tools beyond reading and editing files.">
          {#snippet actions()}<Button onclick={openDialog}><Plus /> Add server</Button>{/snippet}
        </EmptyState>
      </div>
    {:else}
      <Section title="Servers">
        {#snippet aside()}<span class="text-fg-subtle text-xs tabular-nums">{mcp.data.servers.length}</span>{/snippet}
        {#each mcp.data.servers as server (`${server.scope}:${server.name}`)}
          {const inactive = $derived(server.shadowedBy !== null && server.shadowedBy !== undefined)}
          {const health = $derived(healthFor(report, server))}
          <div class="flex flex-wrap items-start gap-3 px-4 py-3" data-testid={`mcp-server-${server.scope}-${server.name}`}>
            <div class="min-w-48 flex-1">
              <div class="flex flex-wrap items-center gap-2">
                <!-- A server another one replaces is shown quieter, in a colour that stays readable. -->
                <span class={["font-medium", inactive ? "text-fg-muted" : "text-fg"]}>{server.name}</span>
                <Chip class={scopeLabels[server.scope].tone} title={scopeLabels[server.scope].hint}>{scopeLabels[server.scope].label}</Chip>
                <Chip mono>{server.transport}</Chip>
                {#if server.approval === "pending"}<Chip tone="warning" title="Claude Code asks before starting servers a project defines">Waiting for approval</Chip>{/if}
                {#if server.approval === "approved"}<Chip tone="success">Approved</Chip>{/if}
                {#if server.approval === "rejected"}<Chip tone="danger">Turned off</Chip>{/if}
                {#if inactive && server.shadowedBy}
                  <Chip tone="warning" title="A server with the same name in a higher-priority place is used instead">Replaced by "{scopeLabels[server.shadowedBy].label}"</Chip>
                {/if}
                {#if health === "missing"}
                  <Chip title="The last check did not mention this server">No result</Chip>
                {:else if health}
                  <Chip tone={healthLabels[health.health].tone} title={report ? `Checked ${dateTime(report.checkedAt)}` : undefined}>{healthLabels[health.health].label}</Chip>
                {/if}
              </div>
              <code class="text-fg-muted mt-1 block text-xs break-all">{endpoint(server)}</code>
              {#if server.envKeys.length + server.headerKeys.length > 0}
                <p class="text-fg-subtle mt-1 text-xs">
                  {server.envKeys.length > 0 ? `Variables: ${server.envKeys.join(", ")}. ` : ""}{server.headerKeys.length > 0 ? `Headers: ${server.headerKeys.join(", ")}. ` : ""}Values are never shown here.
                </p>
              {/if}
              <!-- A server waiting for approval already says so; the check's reason would repeat it. -->
              {#if health && health !== "missing" && explain(health) && !(health.health === "notChecked" && server.approval !== "not-needed" && server.approval !== "approved")}
                <p class={["mt-1 text-xs", health.health === "failed" ? "text-danger-fg" : "text-fg-muted"]}>{explain(health)}</p>
              {/if}
              {#if health && health !== "missing" && health.health === "needsAuth"}
                <SignIn name={server.name} folder={signInFolder(server, project?.path ?? null)} {environment} />
              {/if}
              {#if server.scope === "project" && approvalOf(server.rejectedIn).blocked}
                <p class="text-fg-muted mt-1 text-xs">{approvalOf(server.rejectedIn).blocked}</p>
              {:else if server.scope !== "project" && server.approval === "rejected"}
                <p class="text-fg-muted mt-1 text-xs">Turned off from inside Claude Code. To turn it on again, type /mcp in a session in this project.</p>
              {/if}
              {#each server.problems as problem (problem)}
                <p class="text-warning-fg mt-1 text-xs">{problem}</p>
              {/each}
            </div>
            <div class="flex shrink-0 items-center gap-1">
              {#if server.scope === "project" && localLayer}
                {#if approvalOf(server.rejectedIn).askAgain}
                  <Button variant="outline" size="sm" disabled={runner.busy} title="Claude Code forgets what you chose for this project's servers and asks again" onclick={askAgain}>Ask me again</Button>
                {/if}
                {#if server.approval !== "approved"}<Button variant="outline" size="sm" disabled={changes.busy || approvalOf(server.rejectedIn).blocked !== null} onclick={() => decide(server, true)}>Approve</Button>{/if}
                {#if server.approval !== "rejected"}<Button variant="ghost" size="sm" disabled={changes.busy} onclick={() => decide(server, false)}>Turn off</Button>{/if}
              {/if}
              {#if canSignOut(server)}<SignOut {server} cwd={project?.path} />{/if}
              {#if server.owner !== "managed"}
                <Button variant="ghost" size="icon-sm" aria-label={`Copy or move ${server.name}`} title="Copy or move" disabled={runner.busy} onclick={() => (copying = server)}><Files /></Button>
                <Button variant="ghost" size="icon-sm" aria-label={`Change ${server.name}`} title="Change" disabled={runner.busy} onclick={() => openEdit(server)}><Pencil /></Button>
                <Button variant="ghost" size="icon-sm" aria-label={`Remove ${server.name}`} title="Remove" onclick={() => (removing = server)}><Trash2 /></Button>
              {/if}
            </div>
          </div>
        {/each}
      </Section>
    {/if}

    {#if mcp.data.projectFile}
      <Section title="The project's .mcp.json" description="Shared with everyone on the project. Keep credentials out of it: write ${'{'}NAME} and set the value in your environment." plain>
        {#if showRaw}
          <RawFileEditor file={mcp.data.projectFile.file} feature="mcp" summary="Edited .mcp.json as text" template={'{\n  "mcpServers": {}\n}\n'} rows={14} />
        {:else}
          <div><Button variant="outline" onclick={() => (showRaw = true)}>Edit as text</Button></div>
        {/if}
      </Section>
    {/if}
  {/if}
</Page>

<CopyServerDialog server={copying} onclose={() => (copying = null)} />

<Dialog bind:open={() => dialogOpen, (open) => (open ? (dialogOpen = true) : void closeAdd())}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-xl">
    <form
      class="flex min-h-0 flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void add();
      }}
    >
      <DialogHeader>
        <DialogTitle>Add an MCP server</DialogTitle>
        <DialogDescription>{scopeLabels[target].hint}</DialogDescription>
      </DialogHeader>

      <div class="flex min-h-0 flex-col gap-4 overflow-y-auto pr-1">
        <div class="flex flex-col gap-1.5">
          <Label for="mcp-name">Name</Label>
          <Input id="mcp-name" bind:value={name} placeholder="github" spellcheck={false} autocomplete="off" class="font-mono" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label>Who is it for</Label>
          <Segmented label="Who is it for" value={target} options={targets} onchange={(scope) => (target = scope)} />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label>Kind</Label>
          <Segmented
            label="Kind"
            value={kind}
            options={[
              { value: "stdio", label: "A program on this computer" },
              { value: "http", label: "A web address" },
            ]}
            onchange={(next) => ((kind = next), (pairs = {}))}
          />
        </div>

        {#if kind === "stdio"}
          <div class="flex flex-col gap-1.5">
            <Label for="mcp-command">Program</Label>
            <Input autocomplete="off" id="mcp-command" bind:value={command} placeholder="npx" spellcheck={false} class="font-mono text-xs" />
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="mcp-args">Arguments, one per line</Label>
            <Textarea autocomplete="off" id="mcp-args" bind:value={argsText} rows={3} spellcheck={false} class="font-mono text-xs" placeholder={argsPlaceholder} />
          </div>
          <div class="flex flex-col gap-1.5">
            <Label>Environment variables</Label>
            <KeyValueList entries={pairs} label="Environment variables" secretKeys={Object.keys(pairs)} empty="None." bind:pending={pairPending} onchange={(next) => (pairs = next)} />
          </div>
        {:else}
          <div class="flex flex-col gap-1.5">
            <Label for="mcp-url">Address</Label>
            <Input autocomplete="off" id="mcp-url" bind:value={url} placeholder="https://mcp.example.com/mcp" spellcheck={false} class="font-mono text-xs" />
          </div>
          <div class="flex flex-col gap-1.5">
            <Label>Headers</Label>
            <KeyValueList entries={pairs} label="Headers" secretKeys={Object.keys(pairs)} keyPlaceholder="Authorization" valuePlaceholder={"Bearer ${TOKEN}"} empty="None." bind:pending={pairPending} onchange={(next) => (pairs = next)} />
          </div>
        {/if}

        {#if target === "project"}
          <Notice tone="info">This file is shared. Write credentials as a reference, such as <code>${"{"}GITHUB_TOKEN}</code>, and set the real value in your own environment.</Notice>
        {:else}
          <Notice tone="info">Claude Code stores this entry itself, so it is added by running <code>claude mcp add-json</code>. You will see its output.</Notice>
        {/if}
        {#each [...problems, ...addCautions] as problem (problem)}
          <Notice tone="warning">{problem}</Notice>
        {/each}
      </div>

      <DialogFooter>
        <Button type="button" variant="outline" onclick={() => (dialogOpen = false)}>Cancel</Button>
        <Button type="submit" disabled={checking || runner.busy || !name.trim() || (kind === "stdio" ? !command.trim() : !url.trim())}>{addCautions.length > 0 ? "Add anyway" : "Add server"}</Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>

<Dialog bind:open={() => editing !== null, (open) => !open && void closeEdit()}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-xl">
    {#if editing}
      <form
        class="flex min-h-0 flex-col gap-4"
        onsubmit={(event) => {
          event.preventDefault();
          void saveEdit();
        }}
      >
        <DialogHeader>
          <DialogTitle>Change the server "{editing.name}"</DialogTitle>
          <DialogDescription>{scopeLabels[editing.scope].hint} Only what you change here is changed.</DialogDescription>
        </DialogHeader>

        <div class="flex min-h-0 flex-col gap-4 overflow-y-auto pr-1">
          {#if editRemote}
            <div class="flex flex-col gap-1.5">
              <Label for="mcp-edit-url">Address</Label>
              <Input autocomplete="off" id="mcp-edit-url" bind:value={editUrl} spellcheck={false} class="font-mono text-xs" />
            </div>
          {:else}
            <div class="flex flex-col gap-1.5">
              <Label for="mcp-edit-command">Program</Label>
              <Input autocomplete="off" id="mcp-edit-command" bind:value={editCommand} spellcheck={false} class="font-mono text-xs" />
            </div>
            <div class="flex flex-col gap-1.5">
              <Label for="mcp-edit-args">Arguments, one per line</Label>
              <Textarea autocomplete="off" id="mcp-edit-args" bind:value={editArgs} rows={3} spellcheck={false} class="font-mono text-xs" />
              <p class="text-fg-muted text-xs">A hidden value is shown as dots. Leave such a line as it is to keep the value, or type a new one over it.</p>
            </div>
          {/if}

          {#if editKeys.length > 0}
            <div class="flex flex-col gap-1.5">
              <span class="text-fg text-sm font-medium">{editRemote ? "Headers" : "Environment variables"} it has now</span>
              <ul class="divide-line-subtle rounded-control divide-y border">
                {#each editKeys as key (key)}
                  {const removed = $derived(editRemove.includes(key))}
                  <li class="flex items-center gap-3 px-3 py-1.5">
                    <code class={["min-w-0 flex-1 truncate text-xs", removed ? "text-fg-muted line-through" : "text-fg"]}>{key}</code>
                    <span class="text-fg-muted text-xs">{removed ? "Will be removed" : key in editSet ? "New value below" : "Value kept"}</span>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      aria-label={removed ? `Keep the ${pairWord} ${key}` : `Remove the ${pairWord} ${key}`}
                      onclick={() => (editRemove = removed ? editRemove.filter((name) => name !== key) : [...editRemove, key])}
                    >
                      {removed ? "Keep" : "Remove"}
                    </Button>
                  </li>
                {/each}
              </ul>
              <p class="text-fg-muted text-xs">Their values are not shown and stay as they are. To change one, add it below under the same name.</p>
            </div>
          {/if}
          <div class="flex flex-col gap-1.5">
            <Label>{editRemote ? "Headers" : "Environment variables"} to add or replace</Label>
            <KeyValueList
              entries={editSet}
              label={editRemote ? "Headers to add or replace" : "Environment variables to add or replace"}
              secretKeys={Object.keys(editSet)}
              keyPlaceholder={editRemote ? "Authorization" : undefined}
              empty="None."
              bind:pending={pairPending}
              onchange={(next) => (editSet = next)}
            />
          </div>

          {#if editing.scope === "project"}
            <Notice tone="info">This file is shared. Write credentials as a reference, such as <code>${"{"}GITHUB_TOKEN}</code>.</Notice>
          {:else}
            <Notice tone="info">Claude Code stores this server itself, so it is changed by asking Claude Code to remove it and add the changed one. If that fails, it is put back as it was.</Notice>
          {/if}
          {#if editProblem}<Notice tone="warning">{editProblem}</Notice>{/if}
          {#each editCautions as caution (caution)}<Notice tone="warning">{caution}</Notice>{/each}
        </div>

        <DialogFooter>
          <Button type="button" variant="outline" onclick={() => (editing = null)}>Cancel</Button>
          <Button type="submit" disabled={saving || changes.busy || runner.busy || (editRemote ? !editUrl.trim() : !editCommand.trim())}>
            {editCautions.length > 0 ? "Save anyway" : editing.scope === "project" ? "Review and save" : "Save changes"}
          </Button>
        </DialogFooter>
      </form>
    {/if}
  </DialogContent>
</Dialog>

<Dialog open={removing !== null} onOpenChange={(open) => !open && (removing = null)}>
  <DialogContent class="sm:max-w-md">
    <DialogHeader>
      <DialogTitle>Remove the server "{removing?.name}"?</DialogTitle>
      <DialogDescription>
        {#if removing?.scope === "project"}
          It is removed from the project's .mcp.json, for everyone on the project. A copy of the file is kept in History.
        {:else}
          Claude Code removes it from its own records. To get it back you add it again, including any credentials.
        {/if}
      </DialogDescription>
    </DialogHeader>
    <DialogFooter>
      <Button variant="outline" onclick={() => (removing = null)}>Keep it</Button>
      <Button variant="destructive" onclick={() => removing && remove(removing)}>Remove</Button>
    </DialogFooter>
  </DialogContent>
</Dialog>

<Dialog bind:open={confirmCheck}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-lg">
    <DialogHeader>
      <DialogTitle>Check connections?</DialogTitle>
      <DialogDescription>
        Claude Code connects to each server and reports how it went. To do that it starts the programs below {place} and contacts the addresses,
        just as it does when a session begins.
      </DialogDescription>
    </DialogHeader>
    <div class="flex min-h-0 flex-col gap-3 overflow-y-auto pr-1">
      {#if plan.starting.length > 0}
        <div class="flex flex-col gap-1.5">
          <span class="text-fg text-sm font-medium">Will be started or contacted</span>
          <ul class="divide-line-subtle rounded-control divide-y border">
            {#each plan.starting as server (`${server.scope}:${server.name}`)}
              <li class="flex flex-col gap-0.5 px-3 py-1.5">
                <span class="text-fg text-sm">{server.name} <span class="text-fg-muted text-xs">{howItStarts(server, place)}</span></span>
                <code class="text-fg-muted text-xs break-all">{endpoint(server)}</code>
              </li>
            {/each}
          </ul>
        </div>
      {:else}
        <p class="text-fg-muted">None of the servers listed here will be started.</p>
      {/if}
      {#if plan.skipped.length > 0}
        <div class="flex flex-col gap-1.5">
          <span class="text-fg text-sm font-medium">Left alone</span>
          <ul class="flex flex-col gap-1">
            {#each plan.skipped as item (`${item.server.scope}:${item.server.name}`)}
              <li class="text-fg-muted text-xs"><span class="text-fg">{item.server.name}</span>: {item.reason}, so Claude Code does not start it.</li>
            {/each}
          </ul>
        </div>
      {/if}
      <p class="text-fg-muted text-xs">Servers that come with plugins you have turned on are started too, and any connectors from your claude.ai account are contacted. Nothing is changed by the check.</p>
    </div>
    <DialogFooter>
      <Button variant="outline" onclick={() => (confirmCheck = false)}>Cancel</Button>
      <Button onclick={startCheck}>Check now</Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
