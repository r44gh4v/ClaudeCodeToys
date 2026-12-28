<script lang="ts">
  import { untrack } from "svelte";
  import ArrowRight from "@lucide/svelte/icons/arrow-right";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import LayoutList from "@lucide/svelte/icons/layout-list";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import History from "@lucide/svelte/icons/history";
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { toast } from "svelte-sonner";
  import InstallSteps from "@/components/InstallSteps.svelte";
  import { Button, Chip, EmptyState, ErrorState, LoadingRows, Notice, Page, Row, ScopeStack, Section, scopeMeta } from "@/design-system";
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
  const documentCount = (kind: "skill" | "agent") => (documents.data?.items ?? []).filter((item) => item.kind === kind).length;
  const brokenServers = $derived((servers.data?.servers ?? []).filter((server) => server.problems.length > 0));

  const active = $derived(status.data?.installations.find((installation) => installation.active));
  // One is active as soon as any reports a version, so without one this is a program that did not.
  const found = $derived(status.data?.installations[0]);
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

  // Things worth the user's attention, most serious first.
  const attention = $derived.by(() => {
    const items: { id: string; tone: "danger" | "warning" | "info"; title: string; body: string; action?: { label: string; run: () => void }; install?: boolean }[] = [];
    if (status.data && status.data.installations.length === 0) {
      items.push({
        id: "install",
        tone: "warning",
        title: "Claude Code is not installed in this environment",
        body: "You can still view and edit settings. To install it, follow the steps below.",
        install: true,
      });
    }
    for (const layer of settings.data?.layers ?? []) {
      if (layer.parseProblem) {
        items.push({
          id: `invalid ${layer.file.path}`,
          tone: "danger",
          title: `${scopeMeta[layer.scope].label} settings file is not valid JSON`,
          body: `Claude Code ignores this file until it is fixed. Line ${layer.parseProblem.line}: ${layer.parseProblem.message}.`,
          action: { label: "Open in the raw editor", run: () => router.navigate("settings", { scope: layer.scope, view: "raw" }) },
        });
      }
    }
    const ignored = (settings.data?.effective.resolutions ?? []).filter((resolution) => resolution.ignored.length > 0);
    for (const resolution of ignored.slice(0, 3)) {
      items.push({
        id: `ignored ${resolution.key}`,
        tone: "warning",
        title: `"${resolution.key}" is set where Claude Code ignores it`,
        body: resolution.ignored[0]!.reason,
        action: { label: "Show the setting", run: () => router.navigate("settings", { key: resolution.key }) },
      });
    }
    // What Diagnostics found beyond what is said above. Other settings findings
    // are only counted.
    const findings = furtherFindings(diagnostics.data?.findings ?? [], {
      notInstalled: status.data?.installations.length === 0,
      invalidFile: (settings.data?.layers ?? []).some((layer) => layer.parseProblem),
      ignoredKeys: ignored.slice(0, 3).map((resolution) => resolution.key),
    });
    const listed = findings.filter((finding) => finding.area !== "Settings").slice(0, 4);
    for (const [place, finding] of listed.entries()) {
      const [path = "", search = ""] = (finding.route ?? "diagnostics").split("?");
      items.push({
        id: `finding ${place} ${finding.id}`,
        tone: finding.severity === "danger" ? "danger" : "warning",
        title: finding.title,
        body: finding.detail,
        action: { label: finding.actionLabel ?? "Show", run: () => router.navigate(path, Object.fromEntries(new URLSearchParams(search))) },
      });
    }
    const unlisted = findings.length - listed.length;
    if (unlisted > 0) {
      items.push({
        id: "more",
        tone: "info",
        title: `Diagnostics found ${unlisted} ${items.length > 0 ? "more " : ""}${unlisted === 1 ? "problem" : "problems"}`,
        body: "Each is explained on the Diagnostics page.",
        action: { label: "Open Diagnostics", run: () => router.navigate("diagnostics") },
      });
    }
    for (const notice of unread.slice(0, 1)) {
      const added = notice.diff.changes.filter((change) => change.change === "added").length;
      const removed = notice.diff.changes.filter((change) => change.change === "removed").length;
      items.push({
        id: `notice ${notice.id}`,
        tone: "info",
        title: changeTitle(notice.diff),
        body: `${added} new, ${removed} removed and ${notice.diff.changes.length - added - removed} changed options and settings were found.`,
        action: { label: "See what changed", run: () => (reading = notice.id) },
      });
    }
    return items;
  });

  // A check that could not run is not a check that passed.
  const failed = $derived(
    [
      { what: "Diagnostics", query: diagnostics },
      { what: "The MCP servers", query: servers },
      { what: "Your settings", query: settings },
      { what: "What changed in Claude Code", query: notices },
    ].filter((source) => source.query.error),
  );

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
</script>

<ChangesDialog notice={unread.find((notice) => notice.id === reading) ?? null} onclose={() => (reading = null)} onread={read} />

<Page title="Overview" description="What is installed, how it is configured, and anything that needs a look.">
  {#snippet actions()}
    <Button variant="ghost" size="sm" onclick={() => router.navigate("preferences", { section: "overview" })}><LayoutList /> Arrange</Button>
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
      <EmptyState icon={LayoutList} title="Every section is hidden" description="Choose what the Overview shows, and in which order, on the Preferences page.">
        {#snippet actions()}
          <Button variant="outline" size="sm" onclick={() => router.navigate("preferences", { section: "overview" })}>Arrange the Overview</Button>
        {/snippet}
      </EmptyState>
    {/if}
  {/each}
</Page>

<!-- The bench: one line that says what you are working with. -->
{#snippet statusSection()}
  <section class="bg-surface rounded-surface shadow-raised flex items-center gap-6 border-[length:var(--border-w)] px-5 py-4">
    <div class="min-w-0 flex-1">
      <div class="text-fg-subtle text-xs font-medium tracking-wide uppercase">Claude Code in {env?.label ?? "this environment"}</div>
      {#if status.isPending}
        <div class="text-fg-muted mt-1.5 text-xl" aria-busy="true">Checking…</div>
      {:else if status.error}
        <div class="mt-2"><ErrorState message={status.error.message} detail={status.error.detail} onretry={() => status.refetch()} /></div>
      {:else if active}
        <div class="mt-1 flex items-baseline gap-3">
          <span class="font-display text-fg text-3xl font-semibold tracking-tight tabular-nums">{active.version}</span>
          <span class="text-success-fg flex items-center gap-1 font-medium"><CircleCheck class="size-4" /> Installed</span>
        </div>
        <code class="text-fg-muted mt-1 block truncate text-xs" title={active.path}>{active.path}</code>
      {:else if found}
        <div class="text-fg mt-1.5 text-xl font-semibold">Found, but it did not report a version</div>
        <code class="text-fg-muted mt-1 block truncate text-xs" title={found.path}>{found.path}</code>
        <Button variant="outline" size="sm" class="mt-2" onclick={() => router.navigate("environments")}>See why</Button>
      {:else}
        <div class="text-fg mt-1.5 text-xl font-semibold">Not installed</div>
      {/if}
    </div>
    <div class="border-line-subtle flex shrink-0 flex-col gap-1 border-l pl-6">
      <div class="text-fg-subtle text-xs font-medium tracking-wide uppercase">Working on</div>
      <div class="text-fg font-medium">{project?.name ?? "No project selected"}</div>
      <button type="button" class="text-brand-fg flex items-center gap-1 text-left hover:underline" onclick={() => router.navigate("projects")}>
        {project ? "Switch project" : "Choose a project"} <ArrowRight class="size-3.5" />
      </button>
    </div>
  </section>
{/snippet}

{#snippet attentionSection()}
  {#if attention.length > 0 || failed.length > 0}
    <Section title="Needs a look" plain>
      <div class="flex flex-col gap-2">
        {#each failed as source (source.what)}
          <ErrorState message={`${source.what} could not be checked. ${source.query.error?.message ?? ""}`} onretry={() => source.query.refetch()} />
        {/each}
        <!-- Not keyed by position in the whole list: a finding that arrives later would replace the buttons below it, and focus with them. -->
        {#each attention as item (item.id)}
          <Notice tone={item.tone} title={item.title}>
            {item.body}
            {#snippet actions()}
              {#if item.action}<Button variant="outline" size="sm" onclick={item.action.run}>{item.action.label}</Button>{/if}
            {/snippet}
          </Notice>
          <!-- Below the notice, not in it: a warning is read out whole when it appears. -->
          {#if item.install && env}
            <div class="bg-surface rounded-surface border-[length:var(--border-w)] px-4 py-3">
              <InstallSteps {env} checking={checkingInstall} oncheck={checkInstall} />
            </div>
          {/if}
        {/each}
      </div>
    </Section>
  {/if}
{/snippet}

{#snippet settingsSection()}
  <Section title="Where your settings come from" description="Claude Code combines these files. Later ones override earlier ones.">
    {#snippet aside()}
      <Button variant="ghost" size="sm" onclick={() => router.navigate("settings")}>Open settings <ArrowRight /></Button>
    {/snippet}
    {#if settings.isPending}
      <div class="p-4 text-fg-muted" aria-busy="true">Reading settings files…</div>
    {:else if settings.error}
      <div class="p-4"><ErrorState message={settings.error.message} detail={settings.error.detail} onretry={() => settings.refetch()} /></div>
    {:else}
      {#each (["user", "project", "local", "managed"] as const) as scope (scope)}
        {const layers = $derived((settings.data?.layers ?? []).filter((layer) => layer.scope === scope))}
        {const present = $derived(layers.filter((layer) => layer.exists))}
        {const count = $derived(layerKeys(scope))}
        <Row title={scopeMeta[scope].label} description={scopeMeta[scope].affects} muted={present.length === 0}>
          {#snippet leading()}
            <ScopeStack contributors={present.length > 0 ? [scope] : []} winner={present.length > 0 ? scope : null} />
          {/snippet}
          {#snippet meta()}
            {#if layers.length === 0}
              <span class="text-fg-subtle text-xs">Choose a project to see its {scope} settings.</span>
            {:else if present.length === 0}
              <span class="text-fg-subtle text-xs">
                {scope === "managed"
                  ? "No organisation policy on this computer. Only an administrator can add one."
                  : "No file yet. It is created when you change a setting at this level."}
              </span>
            {:else}
              {#each present as layer (layer.file.path)}
                <code class="text-fg-muted text-xs break-all">{layer.file.path}</code>
              {/each}
            {/if}
          {/snippet}
          {#snippet control()}
            {#if present.length > 0}
              <span class="text-fg-muted tabular-nums">{count} {count === 1 ? "setting" : "settings"}</span>
            {/if}
          {/snippet}
        </Row>
      {/each}
    {/if}
  </Section>
{/snippet}

{#snippet extensionsSection()}
  <Section title="What Claude Code has to work with" description="For this environment and the selected project.">
    <Row title="MCP servers">
      {#snippet meta()}
        {#if servers.error}
          <span class="text-danger-fg text-xs">Could not be read.</span>
        {:else if servers.isPending}
          <span class="text-fg-subtle text-xs" aria-busy="true">Reading…</span>
        {:else}
          <span class="text-fg-muted text-xs">
            {servers.data?.servers.length ?? 0} configured{brokenServers.length > 0 ? `, ${brokenServers.length} with a problem` : ""}
          </span>
        {/if}
      {/snippet}
      {#snippet control()}<Button variant="ghost" size="sm" onclick={() => router.navigate("mcp")}>Open MCP servers <ArrowRight /></Button>{/snippet}
    </Row>
    <Row title="Skills and agents">
      {#snippet meta()}
        {#if documents.error}
          <span class="text-danger-fg text-xs">Could not be read.</span>
          <Button variant="outline" size="sm" onclick={() => documents.refetch()}>Try again</Button>
        {:else if documents.isPending}
          <span class="text-fg-subtle text-xs" aria-busy="true">Reading…</span>
        {:else}
          <span class="text-fg-muted text-xs">
            {documentCount("skill")} {documentCount("skill") === 1 ? "skill" : "skills"}, {documentCount("agent")} {documentCount("agent") === 1 ? "agent" : "agents"}
          </span>
        {/if}
      {/snippet}
      {#snippet control()}
        <Button variant="ghost" size="sm" onclick={() => router.navigate("skills")}>Open skills <ArrowRight /></Button>
        <Button variant="ghost" size="sm" onclick={() => router.navigate("agents")}>Open agents <ArrowRight /></Button>
      {/snippet}
    </Row>
    <Row title="Last profile applied">
      {#snippet meta()}
        {#if applied.error}
          <span class="text-danger-fg text-xs">Could not be read from History.</span>
        {:else if applied.data?.[0]}
          <span class="text-fg-muted text-xs">{applied.data[0].summary}, {relativeTime(applied.data[0].at)}{undone ? ". Undone since" : ""}</span>
        {:else}
          <span class="text-fg-subtle text-xs">None is recorded in History.</span>
        {/if}
      {/snippet}
      {#snippet control()}<Button variant="ghost" size="sm" onclick={() => router.navigate("profiles")}>Open profiles <ArrowRight /></Button>{/snippet}
    </Row>
  </Section>
{/snippet}

{#snippet historySection()}
  <Section title="Recent changes" description="Changes to configuration files are kept in History, so they can be undone.">
    {#snippet aside()}
      <Button variant="ghost" size="sm" onclick={() => router.navigate("history")}>All history <ArrowRight /></Button>
    {/snippet}
    {#if history.isPending}
      <div class="p-4 text-fg-muted" aria-busy="true">Loading…</div>
    {:else if history.error}
      <div class="p-4"><ErrorState message={history.error.message} detail={history.error.detail} onretry={() => history.refetch()} /></div>
    {:else if recent.length === 0}
      <EmptyState title="No changes yet" description="When you change a setting here, it appears in this list with an Undo button." />
    {:else}
      {#each recent as item (item.kind === "single" ? item.entry.id : item.batch)}
        {#if item.kind === "single"}
          {const entry = $derived(item.entry)}
          <Row title={entry.summary}>
            {#snippet meta()}
              <span class="text-fg-subtle text-xs">{relativeTime(entry.at)}</span>
              <code class="text-fg-muted truncate text-xs" title={entry.file.path}>{entry.file.path}</code>
            {/snippet}
            {#snippet control()}
              <Button variant="ghost" size="sm" disabled={changes.busy} onclick={() => changes.undo(entry.id)}><Undo2 /> Undo</Button>
            {/snippet}
          </Row>
        {:else}
          <!-- One change of several files. Undoing one of its steps would leave it half done, so all of it is undone in History. -->
          <Row title={item.title}>
            {#snippet meta()}
              <span class="text-fg-subtle text-xs">{relativeTime(item.at)}</span>
              <span class="text-fg-muted text-xs">{stepCount(item.steps.length)}</span>
            {/snippet}
            {#snippet control()}
              <Button variant="ghost" size="sm" onclick={() => router.navigate("history", { batch: item.batch })}><History /> Open in History</Button>
            {/snippet}
          </Row>
        {/if}
      {/each}
    {/if}
  </Section>
{/snippet}

{#snippet registrySection()}
  <Section title="What ClaudeCodeToys knows about your version" description="Read from the installed Claude Code itself and from Anthropic's documentation, not from a fixed list.">
    {#snippet aside()}
      <Button variant="outline" size="sm" disabled={rediscovering} onclick={rediscover}>
        <RefreshCw class={rediscovering ? "animate-spin" : ""} /> Rediscover
      </Button>
    {/snippet}
    {#if registry.isPending}
      <LoadingRows rows={1} label="Discovering options" />
    {:else if registry.error}
      <div class="p-4"><ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} /></div>
    {:else}
      <div class="flex flex-wrap gap-x-8 gap-y-3 px-4 py-4">
        {#each totals as total (total.kind)}
          <div>
            <div class="font-display text-fg text-xl font-semibold tabular-nums">{total.count}</div>
            <div class="text-fg-muted text-xs">{kindLabels[total.kind]}</div>
          </div>
        {/each}
      </div>
      {#each registry.data?.notes ?? [] as note (note.message)}
        <div class="text-fg-muted flex items-start gap-2 px-4 py-2.5 text-xs">
          <Chip tone={note.level === "warning" ? "warning" : "neutral"}>{note.level === "warning" ? "Note" : "Source"}</Chip>
          <span class="pt-0.5">{note.message}</span>
        </div>
      {/each}
    {/if}
  </Section>
{/snippet}
