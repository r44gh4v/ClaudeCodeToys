<script lang="ts">
  import { untrack } from "svelte";
  import LayoutList from "@lucide/svelte/icons/layout-list";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { toast } from "svelte-sonner";
  import InstallSteps from "@/components/InstallSteps.svelte";
  import { Button, Chip, EmptyState, ErrorState, LoadingRows, Page, Row, RowMenu, type RowMenuItem, Section, scopeMeta, scopeSentence } from "@/design-system";
  import { type CapabilityKind, type ConfigScope, backend } from "@/lib/ipc";
  import { relativeTime } from "@/lib/format";
  import { groupHistory, stepCount } from "@/lib/history";
  import { mergeOrder } from "@/lib/ordering";
  import { refreshAll, useCommand } from "@/lib/query";
  import { overviewSections } from "@/navigation/overview";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { useEnvironmentStatus, useEnvironments, useProjects } from "@/stores/context.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";
  import { signIns } from "@/stores/sign-in.svelte";
  import ChangesDialog from "./ChangesDialog.svelte";
  import { changeTitle } from "./changes";
  import { furtherFindings, wasUndone } from "./attention";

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

  /** How many problems are listed here. The rest are on the Diagnostics page. */
  const LISTED = 3;

  interface Attention {
    id: string;
    mark: "danger" | "warning" | "info";
    title: string;
    body: string;
    /** The words are the backend's, which puts technical names between backquotes. */
    backquoted?: boolean;
    action?: { label: string; run: () => void };
  }

  const notInstalled = $derived(status.data?.installations.length === 0);

  // What is wrong with the setup, most serious first.
  const problems = $derived.by(() => {
    const items: Attention[] = [];
    for (const layer of settings.data?.layers ?? []) {
      if (layer.parseProblem) {
        items.push({
          id: `invalid ${layer.file.path}`,
          mark: "danger",
          title: `${scopeMeta[layer.scope].label} settings file is not valid JSON`,
          body: `Claude Code ignores this file until it is fixed. Line ${layer.parseProblem.line}: ${layer.parseProblem.message}.`,
          action: { label: "Edit as text", run: () => router.navigate("settings", { scope: layer.scope, view: "raw" }) },
        });
      }
    }
    const ignored = (settings.data?.effective.resolutions ?? []).filter((resolution) => resolution.ignored.length > 0);
    for (const resolution of ignored) {
      items.push({
        id: `ignored ${resolution.key}`,
        mark: "warning",
        title: `"${resolution.key}" is set where Claude Code ignores it`,
        body: resolution.ignored[0]!.reason,
        action: { label: "Show the setting", run: () => router.navigate("settings", { key: resolution.key }) },
      });
    }
    // What Diagnostics found beyond what is said above. Other settings findings
    // are only counted.
    const findings = furtherFindings(diagnostics.data?.findings ?? [], {
      notInstalled,
      invalidFile: (settings.data?.layers ?? []).some((layer) => layer.parseProblem),
      ignoredKeys: ignored.map((resolution) => resolution.key),
    });
    for (const [place, finding] of findings.filter((finding) => finding.area !== "Settings").entries()) {
      const [path = "", search = ""] = (finding.route ?? "diagnostics").split("?");
      items.push({
        id: `finding ${place} ${finding.id}`,
        mark: finding.severity === "danger" ? "danger" : "warning",
        title: finding.title,
        body: finding.detail,
        backquoted: true,
        action: { label: finding.actionLabel ?? "Show", run: () => router.navigate(path, Object.fromEntries(new URLSearchParams(search))) },
      });
    }
    const rank = { danger: 0, warning: 1, info: 2 };
    return {
      listed: items.toSorted((a, b) => rank[a.mark] - rank[b.mark]).slice(0, LISTED),
      total: items.length + findings.filter((finding) => finding.area === "Settings").length,
    };
  });
  const unlisted = $derived(problems.total - problems.listed.length);
  const news = $derived(unread[0]);

  // A check that could not run is not a check that passed.
  const failed = $derived(
    [
      { what: "Diagnostics", query: diagnostics },
      { what: "The MCP servers", query: servers },
      { what: "Your settings", query: settings },
      { what: "What changed in Claude Code", query: notices },
    ].filter((source) => source.query.error),
  );

  const attentionCount = $derived((notInstalled ? 1 : 0) + problems.total + failed.length + (news ? 1 : 0));

  const newsCounts = $derived.by(() => {
    const changes = news?.diff.changes ?? [];
    const added = changes.filter((change) => change.change === "added").length;
    const removed = changes.filter((change) => change.change === "removed").length;
    return `${added} new, ${removed} removed and ${changes.length - added - removed} changed options and settings were found.`;
  });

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
      toast.success("Discovery finished");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Discovery failed.");
    } finally {
      rediscovering = false;
    }
  }

  function layerKeys(scope: ConfigScope): number {
    return (settings.data?.layers ?? []).filter((layer) => layer.scope === scope).reduce((count, layer) => count + Object.keys(layer.value as object).length, 0);
  }

  /** The level in the words of the level sentence, as the title of its row. */
  function levelTitle(scope: ConfigScope): string {
    const words = scopeSentence(scope, project?.name ?? null);
    return words.charAt(0).toUpperCase() + words.slice(1);
  }

  const counted = <Item,>(items: readonly Item[] | undefined, of: (item: Item) => boolean) => (items ?? []).filter(of).length;

  // What is added to Claude Code, each with the page that lists it.
  const tiles = $derived(
    [
      { page: "mcp", label: "MCP servers", query: servers, count: servers.data?.servers.length, note: brokenServers.length > 0 ? `${brokenServers.length} with a problem` : "" },
      { page: "skills", label: "Skills", query: documents, count: documents.data && counted(documents.data.items, (item) => item.kind === "skill"), note: "" },
      { page: "agents", label: "Agents", query: documents, count: documents.data && counted(documents.data.items, (item) => item.kind === "agent"), note: "" },
      { page: "hooks", label: "Hooks", query: hooks, count: hooks.data?.hooks.length, note: "" },
      { page: "plugins", label: "Plugins", query: plugins, count: plugins.data?.plugins.length, note: "" },
    ].map((tile) => ({ ...tile, href: router.href(tile.page) })),
  );
  const unreadable = $derived(
    [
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
          <Button variant="outline" size="sm" onclick={() => router.navigate("preferences", { section: "overview" })}>Arrange the Overview</Button>
        {/snippet}
      </EmptyState>
    {/if}
  {/each}
</Page>

<!-- What you are working with: the version, the sign-in and the project. -->
{#snippet statusSection()}
  <div role="group" aria-label={`Claude Code in ${env?.label ?? "this environment"}`}>
    <Section>
      {#if status.isPending}
        <Row title="Claude Code" description="Looking for it.">
          {#snippet control()}<span aria-busy="true"><Chip busy>Checking</Chip></span>{/snippet}
        </Row>
      {:else if status.error}
        <div class="px-row-x py-row-y"><ErrorState message={status.error.message} detail={status.error.detail} onretry={() => status.refetch()} /></div>
      {:else if active}
        <Row title={`Claude Code ${active.version}`} code={active.path}>
          {#snippet control()}<Chip tone="success">Installed and working</Chip>{/snippet}
        </Row>
      {:else if found}
        <Row title="Found, but it did not report a version" code={found.path}>
          {#snippet control()}<Button variant="outline" size="sm" onclick={() => router.navigate("environments")}>See why</Button>{/snippet}
        </Row>
      {:else}
        <Row title="Claude Code" description="It was not found here.">
          {#snippet control()}<Chip tone="warning">Not installed</Chip>{/snippet}
        </Row>
      {/if}
      {#if status.isPending || active}
        {#if signIn}
          <Row
            title={signIn.signedIn === true ? "Signed in" : signIn.signedIn === false ? "Not signed in" : "Sign-in could not be read"}
            description={`Checked ${relativeTime(signIn.checkedAt)}`}
          />
        {:else}
          <Row title="Sign-in" description="Checked only when you ask, on the Environments page.">
            {#snippet control()}<Button variant="outline" size="sm" href={router.href("environments")}>Open Environments</Button>{/snippet}
          </Row>
        {/if}
      {/if}
      {#if project}
        <Row title={`Working on ${project.name}`} code={project.path} />
      {:else}
        <Row title="No project selected" description="Choose one to see its own settings.">
          {#snippet control()}<Button variant="outline" size="sm" onclick={() => router.navigate("projects")}>Choose a project</Button>{/snippet}
        </Row>
      {/if}
    </Section>
  </div>
{/snippet}

{#snippet attentionSection()}
  {#if attentionCount > 0}
    <Section title="Needs a look" count={attentionCount}>
      {#each failed as source (source.what)}
        <div role="alert">
          <Row title={`${source.what} could not be checked.`} description={source.query.error?.message ?? ""} mark="danger">
            {#snippet control()}<Button variant="outline" size="sm" onclick={() => source.query.refetch()}>Try again</Button>{/snippet}
          </Row>
        </div>
      {/each}
      {#if notInstalled}
        <div role="alert">
          <Row title="Claude Code is not installed in this environment" description="You can still view and edit settings. To install it, follow the steps below." mark="warning" />
        </div>
        <!-- Below the warning, not in it: a warning is read out whole when it appears. -->
        {#if env}
          <div class="px-row-x py-row-y">
            <InstallSteps {env} checking={checkingInstall} oncheck={checkInstall} />
          </div>
        {/if}
      {/if}
      <!-- Not keyed by position in the whole list: a finding that arrives later would replace the buttons below it, and focus with them. -->
      {#each problems.listed as item (item.id)}
        <div role="alert">
          <Row title={item.title} description={item.body} mark={item.mark} backquoted={item.backquoted}>
            {#snippet control()}
              {#if item.action}<Button variant="outline" size="sm" onclick={item.action.run}>{item.action.label}</Button>{/if}
            {/snippet}
          </Row>
        </div>
      {/each}
      {#if unlisted > 0}
        <div role="status">
          <Row
            title={`${unlisted} ${problems.listed.length > 0 || notInstalled ? "more " : ""}${unlisted === 1 ? "problem" : "problems"}`}
            description="Each is explained on the Diagnostics page."
          >
            {#snippet control()}<Button variant="outline" size="sm" onclick={() => router.navigate("diagnostics")}>Show all in Diagnostics</Button>{/snippet}
          </Row>
        </div>
      {/if}
      {#if news}
        <div role="status">
          <Row title={changeTitle(news.diff)} description={newsCounts} mark="info">
            {#snippet control()}<Button variant="outline" size="sm" onclick={() => (reading = news.id)}>See what changed</Button>{/snippet}
          </Row>
        </div>
      {/if}
    </Section>
  {/if}
{/snippet}

{#snippet settingsSection()}
  <Section title="Where your settings come from" description="Claude Code combines these files. Later ones win." plain={settings.isPending || settings.error !== null}>
    {#if settings.isPending}
      <LoadingRows rows={4} label="Reading settings files" />
    {:else if settings.error}
      <ErrorState message={settings.error.message} detail={settings.error.detail} onretry={() => settings.refetch()} />
    {:else}
      {#each (["user", "project", "local", "managed"] as const) as scope (scope)}
        {const layers = $derived((settings.data?.layers ?? []).filter((layer) => layer.scope === scope))}
        {const present = $derived(layers.filter((layer) => layer.exists))}
        {const count = $derived(layerKeys(scope))}
        {#if layers.length === 0}
          <Row title={levelTitle(scope)} description="Choose a project to see these settings." muted />
        {:else}
          <Row
            title={levelTitle(scope)}
            description={present.length > 0
              ? scope === "managed"
                ? "Always wins."
                : undefined
              : scope === "managed"
                ? "No organisation policy on this computer. Only an administrator can add one."
                : "No file yet. It is created when you change a setting at this level."}
            muted={present.length === 0}
            href={router.href("settings", { scope })}
          >
            {#snippet meta()}
              {#each present as layer (layer.file.path)}
                <code class="text-fg-subtle w-full text-xs wrap-anywhere">{layer.file.path}</code>
              {/each}
            {/snippet}
            {#snippet control()}
              {#if present.length > 0}
                <span class="text-fg-muted text-xs tabular-nums">{count} {count === 1 ? "setting" : "settings"}</span>
              {/if}
            {/snippet}
          </Row>
        {/if}
      {/each}
    {/if}
  </Section>
{/snippet}

{#snippet figure(value: number | undefined, label: string, note: string, state: { isPending: boolean; error: unknown })}
  <span class="text-fg block text-xl font-medium tabular-nums">
    {#if state.error}–{:else if state.isPending}<span aria-busy="true">…</span>{:else}{value ?? 0}{/if}
  </span>
  <span class="text-fg-muted block text-xs">{label}</span>
  {#if state.error}
    <span class="text-danger-fg block text-caption">Could not be read</span>
  {:else if note}
    <span class="text-warning-fg block text-caption">{note}</span>
  {/if}
{/snippet}

{#snippet extensionsSection()}
  <Section title="What Claude Code has to work with">
    <ul class="grid grid-cols-2 p-1.5 sm:grid-cols-5" aria-label="Added to Claude Code">
      {#each tiles as tile (tile.page)}
        <li class="min-w-0">
          <a class="hover:bg-hover active:bg-active rounded-control block h-full py-2.5 pr-2 pl-4.5" href={tile.href}>
            {@render figure(tile.count, tile.label, tile.note, tile.query)}
          </a>
        </li>
      {/each}
    </ul>
    {#each unreadable as source (source.what)}
      <div role="alert">
        <Row title={`${source.what} could not be read.`} description={source.query.error?.message ?? ""} mark="danger">
          {#snippet control()}<Button variant="outline" size="sm" onclick={() => source.query.refetch()}>Try again</Button>{/snippet}
        </Row>
      </div>
    {/each}
    <Row
      title="Last profile applied"
      description={applied.error
        ? "Could not be read from History."
        : applied.data?.[0]
          ? `${applied.data[0].summary}, ${relativeTime(applied.data[0].at)}${undone ? ". Undone since" : ""}`
          : "None is recorded in History."}
      href={router.href("profiles")}
    />
  </Section>
{/snippet}

{#snippet historySection()}
  <Section title="Recent changes" plain={history.isPending || history.error !== null}>
    {#snippet aside()}
      <Button variant="ghost" size="sm" href={router.href("history")}>All history</Button>
    {/snippet}
    {#if history.isPending}
      <LoadingRows rows={3} label="Loading the recent changes" />
    {:else if history.error}
      <ErrorState message={history.error.message} detail={history.error.detail} onretry={() => history.refetch()} />
    {:else if recent.length === 0}
      <EmptyState title="No changes yet" description="When you change a setting here, it appears in this list with an Undo button." />
    {:else}
      {#each recent as item (item.kind === "single" ? item.entry.id : item.batch)}
        {#if item.kind === "single"}
          {const entry = $derived(item.entry)}
          <Row title={entry.summary}>
            {#snippet meta()}
              <span class="text-fg-muted text-xs">{relativeTime(entry.at)}</span>
              <code class="text-fg-subtle min-w-0 text-xs wrap-anywhere">{entry.file.path}</code>
            {/snippet}
            {#snippet control()}
              <Button variant="outline" size="sm" aria-label={`Undo: ${entry.summary}`} disabled={changes.busy} onclick={() => changes.undo(entry.id)}>Undo</Button>
            {/snippet}
          </Row>
        {:else}
          <!-- One change of several files. Undoing one of its steps would leave it half done, so all of it is undone in History. -->
          <Row title={item.title}>
            {#snippet meta()}
              <span class="text-fg-muted text-xs">{relativeTime(item.at)}</span>
              <span class="text-fg-muted text-xs">{stepCount(item.steps.length)}</span>
            {/snippet}
            {#snippet control()}
              <Button variant="outline" size="sm" onclick={() => router.navigate("history", { batch: item.batch })}>Open in History</Button>
            {/snippet}
          </Row>
        {/if}
      {/each}
    {/if}
  </Section>
{/snippet}

{#snippet registrySection()}
  <Section title="What ClaudeCodeToys knows about your version" description="Read from the installed Claude Code itself and from Anthropic's documentation, not from a fixed list." plain={registry.isPending || registry.error !== null}>
    {#snippet aside()}
      <Button variant="outline" size="sm" aria-disabled={rediscovering} onclick={() => !rediscovering && rediscover()}>
        <RefreshCw class={rediscovering ? "animate-spin" : ""} /> Rediscover
      </Button>
    {/snippet}
    {#if registry.isPending}
      <LoadingRows rows={1} label="Discovering options" />
    {:else if registry.error}
      <ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} />
    {:else}
      <dl class="grid grid-cols-2 p-1.5 sm:grid-cols-5">
        {#each totals as total (total.kind)}
          <div class="flex min-w-0 flex-col-reverse justify-end py-2.5 pr-2 pl-4.5">
            <dt class="text-fg-muted text-xs">{kindLabels[total.kind]}</dt>
            <dd class="text-fg text-xl font-medium tabular-nums">{total.count}</dd>
          </div>
        {/each}
      </dl>
      {#each registry.data?.notes ?? [] as note (note.message)}
        <div class="px-row-x py-row-y flex items-start gap-3">
          <Chip tone={note.level === "warning" ? "warning" : "neutral"}>{note.level === "warning" ? "Note" : "Source"}</Chip>
          <span class="text-fg-muted min-w-0 flex-1 text-xs wrap-anywhere">{note.message}</span>
        </div>
      {/each}
    {/if}
  </Section>
{/snippet}
