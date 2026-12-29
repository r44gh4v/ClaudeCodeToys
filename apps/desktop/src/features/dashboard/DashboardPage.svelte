<script lang="ts">
  import { untrack } from "svelte";
  import LayoutList from "@lucide/svelte/icons/layout-list";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { toast } from "svelte-sonner";
  import FailedRow from "@/components/FailedRow.svelte";
  import { hooksIncomplete, pluginListUnread, serversIncomplete } from "@/components/incomplete";
  import InstallSteps from "@/components/InstallSteps.svelte";
  import { levelName } from "@/components/levels";
  import { Button, Chip, EmptyState, LoadingRows, Page, Row, RowMenu, type RowMenuItem, Section } from "@/design-system";
  import { type CapabilityKind, type ConfigScope, type Finding, backend, toBackendError } from "@/lib/ipc";
  import { relativeTime } from "@/lib/format";
  import { groupHistory, stepCount } from "@/lib/history";
  import { mergeOrder } from "@/lib/ordering";
  import { refreshAll, useCommand } from "@/lib/query";
  import { fileName, shortPath } from "@/lib/short-path";
  import { overviewSections } from "@/navigation/overview";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { useEnvironmentStatus, useEnvironments, useProjects } from "@/stores/context.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";
  import { signIns } from "@/stores/sign-in.svelte";
  import ChangesDialog from "./ChangesDialog.svelte";
  import { changeCounts, changeTitle } from "./changes";
  import { attentionCard, furtherFindings, inDiagnosticsOrder, invalidFileTitle, wasUndone } from "./attention";

  // The sections in the order chosen on the Preferences page, without the
  // hidden ones. Nothing is drawn until the saved layout is known.
  const shown = $derived.by(() => {
    if (!preferences.loaded) return [];
    const hidden = new Set(preferences.dashboard.hidden);
    return mergeOrder(
      overviewSections.map((section) => section.id),
      preferences.dashboard.order,
    ).filter((id) => !hidden.has(id));
  });
  // A hidden section asks the backend for nothing.
  const showing = (...ids: string[]) => ids.some((id) => shown.includes(id));

  const environments = useEnvironments();
  const status = useEnvironmentStatus();
  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const env = $derived(environments.data?.find((item) => item.id === session.environment));

  const settings = useCommand(
    "settings_overview",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending && showing("settings", "attention") },
  );
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["hook-event"] }), {
    staleTime: 5 * 60_000,
    enabled: () => showing("registry"),
  });
  const notices = useCommand("registry_changes", () => ({ environment: session.environment, refresh: false }), { enabled: () => showing("attention") });
  // Steps, not rows: enough of them that the steps of one change can be shown as one.
  const history = useCommand("history_list", () => ({ environment: session.environment, path: null, limit: 60 }), { enabled: () => showing("history") });
  const recent = $derived(groupHistory(history.data ?? []).slice(0, 6));

  const scoped = () => ({ environment: session.environment, projectRoot: project?.path ?? null });
  const ready = () => !projects.isPending;
  const diagnostics = useCommand("diagnostics_run", scoped, { enabled: () => ready() && showing("attention"), staleTime: 60_000 });
  const servers = useCommand("mcp_list", scoped, { enabled: () => ready() && showing("attention", "extensions") });
  const documents = useCommand("docs_list", () => ({ ...scoped(), kinds: ["skill", "agent"] }), { enabled: () => ready() && showing("extensions") });
  const hooks = useCommand("hooks_list", scoped, { enabled: () => ready() && showing("extensions") });
  const plugins = useCommand("plugins_list", scoped, { enabled: () => ready() && showing("extensions") });
  const applied = useCommand("history_list", () => ({ environment: session.environment, path: null, feature: "profiles", limit: 1 }), {
    enabled: () => showing("extensions"),
  });
  // An undo is a History entry of its own, so the apply alone does not say
  // whether the file still holds the profile.
  const restores = useCommand(
    "history_list",
    () => ({ environment: session.environment, path: applied.data?.[0]?.file.path ?? null, feature: "history", limit: 50 }),
    { enabled: () => showing("extensions") && applied.data?.[0] !== undefined },
  );
  const undone = $derived(applied.data?.[0] !== undefined && wasUndone(applied.data[0], restores.data ?? []));
  const brokenServers = $derived((servers.data?.servers ?? []).filter((server) => server.problems.length > 0));

  const active = $derived(status.data?.installations.find((installation) => installation.active));
  // One is active as soon as any reports a version, so without one this is a program that did not.
  const found = $derived(status.data?.installations[0]);
  const signIn = $derived(signIns.of(session.environment));
  const home = $derived(status.data?.environment.home ?? env?.home ?? null);

  let checkingSignIn = $state(false);
  async function checkSignIn() {
    if (checkingSignIn) return;
    checkingSignIn = true;
    try {
      await signIns.check(session.environment);
    } catch (error) {
      toast.error(toBackendError(error).message);
    } finally {
      checkingSignIn = false;
    }
  }
  const unread = $derived((notices.data ?? []).filter((notice) => !notice.acknowledged));

  // Reading the settings or the options can be what notices a change, so the
  // notices are asked for again once either has arrived.
  $effect(() => {
    if (registry.dataUpdatedAt || settings.dataUpdatedAt) void untrack(() => showing("attention") && notices.refetch());
  });

  let reading = $state<string | null>(null);
  const read = (id: string) =>
    void backend
      .call("registry_acknowledge", { id })
      .then(() => refreshAll())
      .catch(() => toast.error("That could not be marked as read."));

  let checkingInstall = $state(false);
  async function checkInstall() {
    checkingInstall = true;
    try {
      const found = await backend.call("environment_status", { environment: session.environment, refresh: true });
      await refreshAll();
      if (found.installations.length === 0) toast.info("Claude Code was not found yet.");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "The check could not be run.");
    } finally {
      checkingInstall = false;
    }
  }

  interface Attention {
    /** The same thing as Diagnostics has it, which gives the row its place. */
    finding?: Finding;
    id: string;
    mark: "danger" | "warning" | "info";
    title: string;
    body: string;
    /** The words are the backend's, which puts technical names between backquotes. */
    backquoted?: boolean;
    action?: { label: string; run: () => void };
  }

  const notInstalled = $derived(status.data?.installations.length === 0);
  const statusShown = $derived(shown.includes("status"));
  let howOpen = $state(false);
  const howId = $props.id();

  const saidBy = (id: string, part: string, value: string) =>
    (diagnostics.data?.findings ?? []).find((finding) => finding.id === id && new URLSearchParams(finding.route?.split("?")[1]).get(part) === value);

  // What is wrong with the setup, most serious first.
  const problems = $derived.by(() => {
    const items: Attention[] = [];
    for (const layer of settings.data?.layers ?? []) {
      if (layer.parseProblem) {
        // In the words of the Diagnostics page, once it has looked.
        const said = saidBy("settings.invalid-json", "scope", layer.scope);
        items.push({
          finding: said,
          id: `invalid ${layer.file.path}`,
          mark: "danger",
          title: said?.title ?? invalidFileTitle(layer.scope, layer.parseProblem.line),
          body: said?.detail ?? "Claude Code ignores the file until it is fixed.",
          action: { label: "Edit as text", run: () => router.navigate("settings", { scope: layer.scope, view: "raw" }) },
        });
      }
    }
    // Where these stand among the rest is for Diagnostics to say, so they are listed once it has:
    // shown sooner, one could move off the card while somebody reaches for its button.
    const ignored = diagnostics.isPending ? [] : (settings.data?.effective.resolutions ?? []).filter((resolution) => resolution.ignored.length > 0);
    for (const resolution of ignored) {
      // In the words of the Diagnostics page, which also knows the setting's plain name.
      const said = saidBy("settings.ignored-here", "key", resolution.key);
      items.push({
        finding: said,
        id: `ignored ${resolution.key}`,
        mark: "warning",
        title: said?.title ?? "A setting has no effect",
        body: said?.detail ?? resolution.ignored[0]!.reason,
        backquoted: true,
        action: { label: "Show the setting", run: () => router.navigate("settings", { key: resolution.key }) },
      });
    }
    // What Diagnostics found beyond what is said above. Other settings findings
    // are only counted.
    const findings = furtherFindings(diagnostics.data?.findings ?? [], {
      notInstalled,
      noVersion: statusShown && found !== undefined && !active,
      invalidFile: (settings.data?.layers ?? []).some((layer) => layer.parseProblem),
      ignoredKeys: ignored.map((resolution) => resolution.key),
    });
    for (const [place, finding] of findings.filter((finding) => finding.area !== "Settings").entries()) {
      const [path = "", search = ""] = (finding.route ?? "diagnostics").split("?");
      items.push({
        finding,
        id: `finding ${place} ${finding.id}`,
        mark: finding.severity === "danger" ? "danger" : "warning",
        title: finding.title,
        body: finding.detail,
        backquoted: true,
        action: { label: finding.actionLabel ?? "Show", run: () => router.navigate(path, Object.fromEntries(new URLSearchParams(search))) },
      });
    }
    return {
      items: inDiagnosticsOrder(items, diagnostics.data?.findings ?? []),
      counted: findings.filter((finding) => finding.area === "Settings").length,
    };
  });
  const news = $derived(unread[0]);

  // A check that could not run is not a check that passed. A section that
  // shows its own failure says it there, and it is not repeated here.
  const failed = $derived(
    [
      { what: "Diagnostics", query: diagnostics, said: false },
      { what: "The MCP servers", query: servers, said: shown.includes("extensions") },
      { what: "Your settings", query: settings, said: shown.includes("settings") },
      { what: "What changed in Claude Code", query: notices, said: false },
    ].filter((source) => source.query.error && !source.said),
  );

  // Without the status card the missing installation is said here.
  const card = $derived(attentionCard(failed, notInstalled && !statusShown, problems.items, problems.counted));

  const kindLabels: Partial<Record<CapabilityKind, string>> = {
    "cli-option": "launch options",
    setting: "settings",
    "env-var": "environment variables",
    "cli-command": "commands",
    "hook-event": "hook events",
  };
  const totals = $derived((registry.data?.totals ?? []).filter((total) => kindLabels[total.kind]));

  let rediscovering = $state(false);
  async function rediscover() {
    rediscovering = true;
    try {
      await backend.call("registry_refresh", { environment: session.environment, refresh: true });
      await refreshAll();
      toast.success("Your version was read again");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Your version could not be read.");
    } finally {
      rediscovering = false;
    }
  }

  function layerKeys(scope: ConfigScope): number {
    return (settings.data?.layers ?? []).filter((layer) => layer.scope === scope).reduce((count, layer) => count + Object.keys(layer.value as object).length, 0);
  }

  const notes = $derived(registry.data?.notes ?? []);

  const counted = <Item,>(items: readonly Item[] | undefined, of: (item: Item) => boolean) => (items ?? []).filter(of).length;

  // What is added to Claude Code, each with the page that lists it. `partial`:
  // a file was left out of the list, so how many there are is not known.
  const tiles = $derived(
    [
      {
        page: "mcp",
        label: "MCP servers",
        query: servers,
        partial: servers.data !== undefined && serversIncomplete(servers.data),
        count: servers.data?.servers.length,
        note: brokenServers.length > 0 ? `${brokenServers.length} with a problem` : "",
      },
      { page: "skills", label: "Skills", query: documents, partial: false, count: documents.data && counted(documents.data.items, (item) => item.kind === "skill"), note: "" },
      { page: "agents", label: "Agents", query: documents, partial: false, count: documents.data && counted(documents.data.items, (item) => item.kind === "agent"), note: "" },
      { page: "hooks", label: "Hooks", query: hooks, partial: hooks.data !== undefined && hooksIncomplete(hooks.data), count: hooks.data?.hooks.length, note: "" },
      { page: "plugins", label: "Plugins", query: plugins, partial: pluginListUnread(plugins.data?.notes, "installed plugins"), count: plugins.data?.plugins.length, note: "" },
    ].map((tile) => ({
      ...tile,
      href: router.href(tile.page),
      unknown: Boolean(tile.query.error) || tile.partial,
      note: tile.query.error ? "" : tile.partial ? "A file could not be read" : tile.note,
    })),
  );
  const unreadable = $derived(
    [
      { what: "MCP servers", query: servers },
      { what: "Skills and agents", query: documents },
      { what: "Hooks", query: hooks },
      { what: "Plugins", query: plugins },
    ].filter((source) => source.query.error),
  );

  const menu = $derived<RowMenuItem[]>([
    { label: "Arrange", hint: "Choose what is shown, and in which order", onselect: () => router.navigate("preferences", { section: "overview" }) },
    ...(project ? [{ label: "Switch project", onselect: () => router.navigate("projects") }] : []),
  ]);
</script>

<ChangesDialog notice={unread.find((notice) => notice.id === reading) ?? null} onclose={() => (reading = null)} onread={read} />

<Page title="Overview" description="How Claude Code is set up here, and anything that needs you.">
  {#snippet actions()}
    <RowMenu label="More for the Overview" items={menu} boxed />
  {/snippet}
  {#each shown as id (id)}
    {#if id === "status"}{@render statusSection()}
    {:else if id === "attention"}{@render attentionSection()}
    {:else if id === "settings"}{@render settingsSection()}
    {:else if id === "extensions"}{@render extensionsSection()}
    {:else if id === "history"}{@render historySection()}
    {:else if id === "registry"}{@render registrySection()}
    {/if}
  {:else}
    {#if preferences.loaded}
      <EmptyState icon={LayoutList} title="Every section is hidden" description="Choose what the Overview shows, and in which order, on the Settings page.">
        {#snippet actions()}
          <Button variant="outline" onclick={() => router.navigate("preferences", { section: "overview" })}>Arrange the Overview</Button>
        {/snippet}
      </EmptyState>
    {/if}
  {/each}
</Page>

<!-- What you are working with: the version, the sign-in and the project. -->
{#snippet statusSection()}
  <!-- A first card stands a step closer to the page's head than a section title does. -->
  <div role="group" aria-label={`Claude Code in ${env?.label ?? "this environment"}`} class={shown[0] === "status" ? "-mt-2" : ""}>
    <Section>
      {#if status.isPending}
        <Row title="Claude Code" description="Looking for it.">
          {#snippet control()}<span aria-busy="true"><Chip busy>Checking</Chip></span>{/snippet}
        </Row>
      {:else if status.error}
        <FailedRow title={status.error.message} detail={status.error.detail} onretry={() => status.refetch()} />
      {:else if active}
        <div title={active.path} class="*:rounded-[inherit]">
          <Row title={`Claude Code ${active.version}`} code={shortPath(active.path, { home })}>
            {#snippet control()}<Chip tone="success">Installed and working</Chip>{/snippet}
          </Row>
        </div>
      {:else if found}
        <div title={found.path} class="*:rounded-[inherit]">
          <Row title="Claude Code" code={shortPath(found.path, { home })}>
            {#snippet control()}
              <Chip tone="warning">No version</Chip>
              <Button variant="outline" onclick={() => router.navigate("environments")}>See why</Button>
            {/snippet}
          </Row>
        </div>
      {:else}
        <div role="alert" class="*:rounded-[inherit]">
          <Row title="Claude Code" description="You can still view and edit settings.">
            {#snippet control()}
              <Chip tone="warning">Not installed</Chip>
              {@render howToInstall()}
            {/snippet}
          </Row>
        </div>
        {@render installSteps()}
      {/if}
      {#if status.isPending || active}
        <div role="status" class="*:rounded-[inherit]">
          {#if signIn?.signedIn === true}
            <Row title="Signed in" description={`Checked ${relativeTime(signIn.checkedAt)}`} />
          {:else}
            <!-- Signed out or unreadable is something to act on, so it is marked and can be asked again. -->
            <Row
              title={!signIn ? "Sign-in not checked" : signIn.signedIn === false ? "Not signed in" : "Sign-in could not be read"}
              description={signIn ? `${signIn.signedIn === false ? "Run `claude` in a terminal to sign in. " : ""}Checked ${relativeTime(signIn.checkedAt)}` : undefined}
              mark={signIn ? "warning" : undefined}
              backquoted
            >
              {#snippet control()}
                <Button variant="outline" aria-disabled={checkingSignIn} onclick={checkSignIn}>{checkingSignIn ? "Checking…" : "Check sign-in"}</Button>
              {/snippet}
            </Row>
          {/if}
        </div>
      {/if}
      {#if project}
        <div title={project.path} class="*:rounded-[inherit]">
          <Row title={`Working on ${project.name}`} code={shortPath(project.path, { home })} />
        </div>
      {:else}
        <Row title="No project selected" description="Choose one to see its own settings.">
          {#snippet control()}<Button variant="outline" onclick={() => router.navigate("projects")}>Choose a project</Button>{/snippet}
        </Row>
      {/if}
    </Section>
  </div>
{/snippet}

{#snippet howToInstall()}
  <Button variant="outline" aria-expanded={howOpen} aria-controls={howOpen ? howId : undefined} onclick={() => (howOpen = !howOpen)}>How to install</Button>
{/snippet}

<!-- Below the warning, not in it: a warning is read out whole when it appears. -->
{#snippet installSteps()}
  {#if howOpen && env}
    <div id={howId} class="px-row-x py-row-y">
      <InstallSteps {env} checking={checkingInstall} oncheck={checkInstall} />
    </div>
  {/if}
{/snippet}

{#snippet attentionSection()}
  {#if card.total > 0}
    <Section title="Needs a look" count={card.total}>
      {#each card.failed as source (source.what)}
        <FailedRow
          title={`${source.what} could not be checked`}
          message={source.query.error?.message}
          detail={source.query.error?.detail}
          onretry={() => source.query.refetch()}
        />
      {/each}
      {#if card.install}
        <div role="alert" class="*:rounded-[inherit]">
          <Row title="Claude Code is not installed in this environment" description="You can still view and edit settings." mark="warning">
            {#snippet control()}{@render howToInstall()}{/snippet}
          </Row>
        </div>
        {@render installSteps()}
      {/if}
      <!-- Not keyed by position in the whole list: a finding that arrives later would replace the buttons below it, and focus with them. -->
      {#each card.problems as item (item.id)}
        <div role="alert" class="*:rounded-[inherit]">
          <Row title={item.title} description={item.body} mark={item.mark} backquoted={item.backquoted}>
            {#snippet control()}
              {#if item.action}<Button variant="outline" onclick={item.action.run}>{item.action.label}</Button>{/if}
            {/snippet}
          </Row>
        </div>
      {/each}
      {#if card.more}
        <div role="status" class="*:rounded-[inherit]">
          <Row title={card.total === 1 ? "Show 1 problem in Diagnostics" : `Show all ${card.total} in Diagnostics`} href={router.href("diagnostics")} />
        </div>
      {/if}
    </Section>
  {:else if diagnostics.isPending}
    <!-- The room of one row, so that the page does not drop when the checks answer. -->
    <Section title="Needs a look" plain>
      <LoadingRows rows={1} label="Looking for problems" />
    </Section>
  {/if}
  {#if news}
    <Section>
      <div role="status" class="*:rounded-[inherit]">
        <Row title={changeTitle(news.diff)} description={changeCounts(news.diff)} mark="info">
          {#snippet control()}<Button variant="outline" onclick={() => (reading = news.id)}>See what changed</Button>{/snippet}
        </Row>
      </div>
    </Section>
  {/if}
{/snippet}

{#snippet settingsSection()}
  <Section title="Where your settings come from" description="Claude Code combines these files. Later ones win." plain={settings.isPending}>
    {#if settings.isPending}
      <LoadingRows rows={4} label="Reading settings files" />
    {:else if settings.error}
      <FailedRow title={settings.error.message} detail={settings.error.detail} onretry={() => settings.refetch()} />
    {:else}
      {#each (["user", "project", "local", "managed"] as const) as scope (scope)}
        {const layers = $derived((settings.data?.layers ?? []).filter((layer) => layer.scope === scope))}
        {const present = $derived(layers.filter((layer) => layer.exists))}
        {const count = $derived(layerKeys(scope))}
        {const broken = $derived(layers.some((layer) => layer.parseProblem))}
        {#if layers.length === 0}
          <!-- Without a project its two levels have no file: one row says so for both. -->
          {#if scope === "project"}<Row title="Project settings" description="Choose a project to see them." muted />{/if}
        {:else}
          <div title={present.map((layer) => layer.file.path).join("\n") || undefined} class="*:rounded-[inherit]">
            <Row
              title={levelName(scope, project?.name ?? null)}
              description={present.length > 0
                ? scope === "managed"
                  ? "Always wins"
                  : undefined
                : scope === "managed"
                  ? "No organisation policy on this computer. Only an administrator can add one."
                  : "No file yet. It is created when you change a setting at this level."}
              code={scope !== "managed" && present[0] ? shortPath(present[0].file.path, { home, project: scope === "user" ? null : project?.path }) : undefined}
              muted={present.length === 0}
              href={router.href("settings", { scope })}
            >
              {#snippet control()}
                {#if present.length > 0}
                  <span class="text-fg-muted text-xs tabular-nums">{broken ? "Not known" : `${count} ${count === 1 ? "setting" : "settings"}`}</span>
                {/if}
              {/snippet}
            </Row>
          </div>
        {/if}
      {/each}
    {/if}
  </Section>
{/snippet}

{#snippet extensionsSection()}
  <Section title="What Claude Code has to work with">
    {#each tiles as tile (tile.page)}
      <!-- Wrapped, so that each row keeps its own address and count whatever stands beside it. -->
      <div class="*:rounded-[inherit]">
        <Row title={tile.label} description={tile.note || undefined} mark={tile.note ? "warning" : undefined} href={tile.href}>
          {#snippet control()}
            <span class="text-fg-muted text-xs tabular-nums">
              <!-- For a list that failed, what went wrong and the way to try again is a row under the counts. -->
              {#if tile.unknown}<span aria-hidden="true">–</span><span class="sr-only">Unknown</span>{:else if tile.query.isPending}<span aria-busy="true">…</span>{:else}{tile.count ?? 0}{/if}
            </span>
          {/snippet}
        </Row>
      </div>
    {/each}
    {#each unreadable as source (source.what)}
      <FailedRow
        title={`${source.what} could not be read`}
        detail={[source.query.error?.message, source.query.error?.detail].filter(Boolean).join("\n")}
        onretry={() => source.query.refetch()}
      />
    {/each}
    <Row
      title="Last profile applied"
      description={applied.error
        ? "Could not be read from History."
        : applied.data?.[0]
          ? `${applied.data[0].summary}, ${relativeTime(applied.data[0].at)}${undone ? ". Undone since" : ""}`
          : "No profile applied yet."}
      href={router.href("profiles")}
    />
  </Section>
{/snippet}

{#snippet historySection()}
  <Section title="Recent changes" plain={history.isPending}>
    {#snippet aside()}
      <!-- Adds no height to the title's line, which it is centred on. -->
      <Button variant="outline" class="-my-1" href={router.href("history")}>All history</Button>
    {/snippet}
    {#if history.isPending}
      <LoadingRows rows={3} label="Loading the recent changes" />
    {:else if history.error}
      <FailedRow title={history.error.message} detail={history.error.detail} onretry={() => history.refetch()} />
    {:else if recent.length === 0}
      <Row title="No changes yet" description="When you change a setting here, it appears in this list with an Undo button." />
    {:else}
      {#each recent as item (item.kind === "single" ? item.entry.id : item.batch)}
        {#if item.kind === "single"}
          {const entry = $derived(item.entry)}
          <Row title={entry.summary}>
            {#snippet meta()}
              <!-- The row's second line, drawn up to where a description stands. -->
              <span class="text-fg-muted -mt-0.75 min-w-0 text-xs wrap-anywhere" title={entry.file.path}>
                {relativeTime(entry.at)} · <code class="text-fg-subtle">{fileName(entry.file.path)}</code>
              </span>
            {/snippet}
            {#snippet control()}
              <Button variant="outline" aria-label={`Undo: ${entry.summary}`} disabled={changes.busy} onclick={() => changes.undo(entry.id)}>Undo</Button>
            {/snippet}
          </Row>
        {:else}
          <!-- One change of several files. Undoing one of its steps would leave it half done, so all of it is undone in History. -->
          <Row title={item.title} description={`${relativeTime(item.at)} · ${stepCount(item.steps.length)}`}>
            {#snippet control()}
              <Button variant="outline" onclick={() => router.navigate("history", { batch: item.batch })}>Open in History</Button>
            {/snippet}
          </Row>
        {/if}
      {/each}
    {/if}
  </Section>
{/snippet}

{#snippet sources()}
  <!-- Warnings first: they are what the mark on the row is about. -->
  <div class="flex flex-col gap-2">
    {#each notes.toSorted((a, b) => Number(b.level === "warning") - Number(a.level === "warning")) as note (note.message)}
      <p class="text-fg-muted text-xs wrap-anywhere">{note.message}</p>
    {/each}
  </div>
{/snippet}

{#snippet partly()}<Chip tone="warning">Some sources not read</Chip>{/snippet}

{#snippet registrySection()}
  <Section title="What ClaudeCodeToys knows about your version" description="Read from your Claude Code and Anthropic's documentation." plain={registry.isPending}>
    {#snippet aside()}
      <Button variant="outline" aria-disabled={rediscovering} onclick={() => !rediscovering && rediscover()}>
        <RefreshCw class={rediscovering ? "animate-spin" : ""} /> Read again
      </Button>
    {/snippet}
    {#if registry.isPending}
      <LoadingRows rows={1} label="Discovering options" />
    {:else if registry.error}
      <FailedRow
        title="Your version could not be read"
        detail={[registry.error.message, registry.error.detail].filter(Boolean).join("\n")}
        onretry={() => registry.refetch()}
      />
    {:else}
      <dl class="grid grid-cols-2 p-1.5 sm:grid-cols-5">
        {#each totals as total (total.kind)}
          <div class="flex min-w-0 flex-col-reverse justify-end py-2.5 pr-2 pl-4.5">
            <dt class="text-fg-muted text-xs">{kindLabels[total.kind]}</dt>
            <dd class="text-fg text-xl font-medium tabular-nums">{total.count}</dd>
          </div>
        {/each}
      </dl>
      {#if notes.length > 0}
        <Row title="Where this comes from" control={notes.some((note) => note.level === "warning") ? partly : undefined} details={sources} />
      {/if}
    {/if}
  </Section>
{/snippet}
