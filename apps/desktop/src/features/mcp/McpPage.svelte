<script lang="ts">
  import { onMount } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Plus from "@lucide/svelte/icons/plus";
  import MiddleEllipsis from "@/components/MiddleEllipsis.svelte";
  import RawFileEditor from "@/components/RawFileEditor.svelte";
  import { levelName, shortProject } from "@/components/levels";
  import {
    Button,
    Card,
    Chip,
    DetailList,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    ErrorState,
    Input,
    KeyValueList,
    Label,
    LoadingRows,
    Notice,
    Page,
    Row,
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
  import { type Tone, canSignOut, explain, healthFor, healthLabels, howItStarts, placeName, signInFolder, startPlan, summary, unlisted } from "./health";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const query = $derived({ environment: session.environment, projectRoot: project?.path ?? null });
  const mcp = useCommand("mcp_list", () => query, { enabled: () => !projects.isPending });
  const settings = useCommand("settings_overview", () => query, { enabled: () => !projects.isPending });
  const localLayer = $derived(settings.data?.layers.find((layer) => layer.scope === "local"));

  /** Where an entry of each level is kept. */
  const scopeHints: Record<McpScope, string> = {
    user: "Stored by Claude Code for you. Loads in every project.",
    project: "In the project's .mcp.json, usually committed to version control.",
    local: "Stored by Claude Code for you. Loads only in this project.",
    managed: "Deployed by an administrator.",
  };
  const who = (scope: McpScope) => levelName(scope, project?.name ?? null);

  // Below this width the state has no column of its own and stands under the name.
  const narrow = new MediaQuery("(max-width: 939.98px)");

  // Servers stand under whom they belong to.
  const groups = $derived(
    (
      [
        ["user", "Yours, in every project"],
        ["local", project ? `Yours, in ${project.name} only` : "Yours, in this project only"],
        ["project", project ? `From the project ${project.name}` : "From the project"],
        ["managed", "From your organisation"],
      ] as const
    )
      .map(([scope, title]) => ({ scope, title, servers: mcp.data?.servers.filter((server) => server.scope === scope) ?? [] }))
      .filter((group) => group.servers.length > 0),
  );

  const projectFile = $derived(mcp.data?.projectFile);

  // Which rows show their details.
  let opened = $state<Record<string, boolean>>({});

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
      label: levelName(scope, shortProject(project?.name)),
      title: scopeHints[scope],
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
  // Said as a state and not by disabling the button, which would lose the focus on it.
  const checkBusy = $derived(runner.busy || connectionChecks.running !== null);

  function startCheck() {
    confirmCheck = false;
    showOutput = false;
    void connectionChecks.run(session.environment, checkRoot);
  }

  let showRaw = $state(false);
  const approvesAllNote = 'The setting "enableAllProjectMcpServers" is on, so every server a project defines starts automatically, including in projects you clone from others.';
  const projectFileNote = "Shared with everyone on the project. Keep credentials out of it: write ${NAME} and set the value in your environment.";
  // One argument per line; the line breaks cannot be written in an attribute.
  const argsPlaceholder = "-y\n@modelcontextprotocol/server-filesystem\n.";
</script>

<!-- A state with nothing to say still has its dot, so that the words of one card stand under each other. -->
{#snippet healthState(state: { tone: Tone; label: string }, sub?: string, title?: string)}
  {#if state.tone === "neutral"}
    <span class="text-fg-muted inline-flex max-w-full flex-col text-xs" {title}>
      <span class="inline-flex min-h-5 items-center gap-2 whitespace-nowrap">
        <span class="rounded-pill bg-fg-subtle size-[calc(var(--spacing)*1.75)] shrink-0" aria-hidden="true" data-dot></span>
        {state.label}
      </span>
      {#if sub}<span class="text-fg-subtle text-caption mt-0.75 pl-3.75 break-words">{sub}</span>{/if}
    </span>
  {:else}
    <Chip tone={state.tone} {sub} {title}>{state.label}</Chip>
  {/if}
{/snippet}

<Page title="MCP servers" description="Add-ons that give Claude more tools, such as your issue tracker or your notes.">
  {#snippet actions()}
    <Button onclick={openDialog}><Plus /> Add server</Button>
    <Button
      variant="outline"
      class="aria-disabled:opacity-50"
      disabled={!mcp.data}
      aria-disabled={checkBusy || undefined}
      title="Asks Claude Code to connect to each server and report the result. This starts the servers."
      onclick={() => {
        if (!checkBusy) confirmCheck = true;
      }}
    >
      {#if checkRunning}<LoaderCircle class="animate-spin" /> Checking…{:else}Check connections{/if}
    </Button>
    <McpTransfer projectRoot={project?.path ?? null} add={addServer} />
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
      <Section>
        <div role="alert">
          <Row
            title="Project servers start without asking"
            description={approvesAllNote}
          >
            {#snippet leading()}<span class="rounded-pill bg-warning mt-1.5 size-[calc(var(--spacing)*1.75)]" aria-hidden="true"></span>{/snippet}
          </Row>
        </div>
      </Section>
    {/if}

    {#if checkRunning}
      <Section>
        <div role="status">
          <Row title="Checking connections" description="Claude Code is starting and contacting each server. This can take up to a minute.">
            {#snippet control()}<Button variant="outline" size="sm" onclick={() => void connectionChecks.cancel()}>Cancel check</Button>{/snippet}
          </Row>
        </div>
      </Section>
    {:else if checkError}
      <Notice tone="danger" title="The check could not be run">{checkError}</Notice>
    {/if}
    {#if report}
      <section aria-label="Connection check">
        <Card class="flex flex-col gap-2">
          <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
            <div class="min-w-0 flex-1 basis-60">
              <p class="text-fg font-medium">Connections checked <time datetime={report.checkedAt} title={dateTime(report.checkedAt)}>{relativeTime(report.checkedAt)}</time></p>
              <p class="text-fg-muted text-xs">{summary(report)}</p>
            </div>
            <Button variant="ghost" size="sm" class="-mr-2" aria-expanded={showOutput} onclick={() => (showOutput = !showOutput)}>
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
                <li class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
                  <code class="text-fg">{other.name}</code>
                  {@render healthState(healthLabels[other.health])}
                  <span class="text-fg-muted">Not listed below: it comes from a plugin or another place this page does not show.</span>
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
        </Card>
      </section>
    {/if}

    {#if mcp.data.servers.length === 0}
      <Section>
        <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">No MCP servers yet. A server gives Claude more tools than it has on its own.</p>
      </Section>
    {/if}
    {#each groups as group (group.scope)}
      <Section title={group.title} count={group.servers.length}>
        {#each group.servers as server (`${server.scope}:${server.name}`)}
          {const key = $derived(`${server.scope}:${server.name}`)}
          {const inactive = $derived(server.shadowedBy !== null && server.shadowedBy !== undefined)}
          {const health = $derived(healthFor(report, server))}
          {const answer = $derived(health === "missing" ? null : health)}
          {const approval = $derived(approvalOf(server.rejectedIn))}
          {const mayDecide = $derived(server.scope === "project" && localLayer !== undefined)}
          {const needsSignIn = $derived(answer?.health === "needsAuth")}
          <!-- A server waiting for approval already says so; the check's reason would repeat it. -->
          {const reason = $derived(
            answer && !(answer.health === "notChecked" && server.approval !== "not-needed" && server.approval !== "approved") ? explain(answer) : null,
          )}
          {const turnedOffInside = $derived(server.scope !== "project" && server.approval === "rejected")}
          {const blocked = $derived(server.scope === "project" ? approval.blocked : null)}
          <!-- A server that waits for approval or is turned off is not checked, and says so already. -->
          {const checkable = $derived(server.approval !== "pending" && server.approval !== "rejected")}
          {const stated = $derived(server.approval !== "not-needed" || inactive || (checkable && (health !== null || checkRunning)))}
          {const isOpen = $derived(opened[key] ?? false)}
          {#snippet states()}
            <span class="flex flex-col items-start gap-1">
              {#if server.approval === "rejected"}<Chip tone="danger">Turned off</Chip>{/if}
              {#if inactive && server.shadowedBy}
                <Chip tone="warning" class="whitespace-normal" title="A server with the same name in a higher-priority place is used instead">Replaced by "{who(server.shadowedBy)}"</Chip>
              {/if}
              {#if server.approval === "pending"}<Chip tone="warning" title="Claude Code asks before starting servers a project defines">Waiting for approval</Chip>{/if}
              {#if checkable && checkRunning && !inactive}
                <Chip busy>Checking</Chip>
              {:else if checkable && health === "missing"}
                {@render healthState({ tone: "neutral", label: "No result" }, undefined, "The last check did not mention this server")}
              {:else if checkable && answer}
                <!-- One that was not checked has no time at which it was. -->
                {const checkedAt = $derived(answer.health === "notChecked" ? undefined : report?.checkedAt)}
                {@render healthState(healthLabels[answer.health], checkedAt ? `Checked ${relativeTime(checkedAt)}` : undefined, checkedAt ? `Checked ${dateTime(checkedAt)}` : undefined)}
              {/if}
              {#if server.approval === "approved"}<Chip tone="success">Approved</Chip>{/if}
            </span>
          {/snippet}
          {#snippet waiting()}
            {#if mayDecide && server.approval !== "approved"}
              <Button variant="outline" size="sm" disabled={changes.busy || blocked !== null} onclick={() => decide(server, true)}>Approve</Button>
              {#if server.approval !== "rejected"}<Button variant="ghost" size="sm" disabled={changes.busy} onclick={() => decide(server, false)}>Turn off</Button>{/if}
            {:else if needsSignIn}
              <Button variant="outline" size="sm" aria-label={`Sign in to ${server.name}`} aria-expanded={opened[key] ?? false} onclick={() => (opened[key] = !opened[key])}>Sign in</Button>
            {/if}
          {/snippet}
          {#snippet closed()}
            <span class="-mt-0.75 block min-w-0 basis-full"><MiddleEllipsis text={endpoint(server)} class="text-fg-subtle" /></span>
            {#if narrow.current && stated && !isOpen}<span class="basis-full">{@render states()}</span>{/if}
            {#if blocked}<span class="text-fg-muted basis-full text-xs">{blocked}</span>{/if}
            {#if turnedOffInside}
              <span class="text-fg-muted basis-full text-xs">Turned off from inside Claude Code. To turn it on again, type /mcp in a session in this project.</span>
            {/if}
            {#each server.problems as problem (problem)}
              <span class="basis-full"><Chip tone="warning" class="whitespace-normal">{problem}</Chip></span>
            {/each}
          {/snippet}
          {#snippet more()}
            <!-- What is left to do stands first, under the button that opened this. -->
            {#if needsSignIn}
              <div class="border-line-subtle mb-2 border-b pb-3 text-xs">
                <SignIn name={server.name} folder={signInFolder(server, project?.path ?? null)} {environment} />
              </div>
            {/if}
            <DetailList>
              <!-- An open row says its state here and not in its head. -->
              {#if stated}
                <dt>Status</dt>
                <dd>
                  {@render states()}
                  {#if reason && answer}<p class={["mt-1 text-xs wrap-anywhere", answer.health === "failed" ? "text-danger-fg" : "text-fg-muted"]}>{reason}</p>{/if}
                </dd>
              {/if}
              {#if server.url}
                <dt>Address</dt>
                <dd><code class="break-all">{showHidden(server.url)}</code></dd>
              {:else}
                <dt>Program</dt>
                <dd><code class="break-all">{showHidden(server.command ?? "")}</code></dd>
                {#if server.args.length > 0}
                  <dt>Arguments</dt>
                  <dd><code class="break-all whitespace-pre-wrap">{showHidden(server.args.join(" "))}</code></dd>
                {/if}
              {/if}
              {#if server.envKeys.length > 0}
                <dt>Environment variables</dt>
                <dd><code class="break-all">{server.envKeys.join(", ")}</code><p class="text-fg-muted text-xs">Values are never shown here.</p></dd>
              {/if}
              {#if server.headerKeys.length > 0}
                <dt>Headers</dt>
                <dd><code class="break-all">{server.headerKeys.join(", ")}</code><p class="text-fg-muted text-xs">Values are never shown here.</p></dd>
              {/if}
              <dt>Kind</dt>
              <dd>
                {server.transport === "stdio" ? "A program on this computer" : server.url ? "A web address" : server.transport}
                <!-- The older or rarer ways of talking to an address are named. -->
                {#if server.url && server.transport !== "http"}<code class="text-fg-muted text-xs">{server.transport}</code>{/if}
              </dd>
              <dt>Who has it</dt>
              <dd>{who(server.scope)}</dd>
              {#snippet actions()}
                {#if server.owner !== "managed"}
                  <Button variant="outline" size="sm" aria-label={`Change ${server.name}`} disabled={runner.busy} onclick={() => openEdit(server)}>Change</Button>
                  <Button variant="outline" size="sm" aria-label={`Copy or move ${server.name}`} disabled={runner.busy} onclick={() => (copying = server)}>Copy or move</Button>
                {/if}
                {#if canSignOut(server)}<SignOut {server} cwd={project?.path} />{/if}
                {#if mayDecide && server.approval === "approved"}
                  <Button variant="ghost" size="sm" disabled={changes.busy} onclick={() => decide(server, false)}>Turn off</Button>
                {/if}
                {#if mayDecide && approval.askAgain}
                  <Button variant="ghost" size="sm" disabled={runner.busy} title="Claude Code forgets what you chose for this project's servers and asks again" onclick={askAgain}>Ask me again</Button>
                {/if}
                {#if server.owner !== "managed"}
                  <Button variant="ghost" size="sm" class="text-danger-fg ml-auto" aria-label={`Remove ${server.name}`} onclick={() => (removing = server)}>Remove</Button>
                {/if}
              {/snippet}
            </DetailList>
          {/snippet}
          <div data-testid={`mcp-server-${server.scope}-${server.name}`}>
            <!-- A server another one replaces is shown quieter, in a colour that stays readable. -->
            <Row
              title={server.name}
              muted={inactive}
              status={stated && !isOpen && !narrow.current ? states : undefined}
              control={(mayDecide && server.approval !== "approved") || needsSignIn ? waiting : undefined}
              meta={closed}
              details={more}
              open={isOpen}
              onopenchange={(open) => (opened[key] = open)}
            />
          </div>
        {/each}
      </Section>
    {/each}

    {#if projectFile}
      {const file = $derived(projectFile.file)}
      {#snippet fileName()}<code>.mcp.json</code>{/snippet}
      {#snippet editAsText()}<Button variant="outline" size="sm" onclick={() => (showRaw = true)}>Edit as text</Button>{/snippet}
      {#snippet text()}<RawFileEditor {file} feature="mcp" summary="Edited .mcp.json as text" template={'{\n  "mcpServers": {}\n}\n'} rows={14} />{/snippet}
      <Section>
        <Row title="Shared server file" titleAside={fileName} description={projectFileNote} control={showRaw ? undefined : editAsText} below={showRaw ? text : undefined} />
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
        <DialogDescription>{scopeHints[target]}</DialogDescription>
      </DialogHeader>

      <div class="flex min-h-0 flex-col gap-4 overflow-y-auto pr-1">
        <div class="flex flex-col gap-1.5">
          <Label for="mcp-name">Name</Label>
          <Input id="mcp-name" bind:value={name} placeholder="github" spellcheck={false} autocomplete="off" class="font-mono" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label>Who is it for</Label>
          <Segmented label="Who is it for" value={target} options={targets} onchange={(scope) => (target = scope)} class="flex-wrap" />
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
          <DialogDescription>{scopeHints[editing.scope]} Only what you change here is changed.</DialogDescription>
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
