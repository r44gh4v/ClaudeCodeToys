<script lang="ts">
  import Blocks from "@lucide/svelte/icons/blocks";
  import { tick } from "svelte";
  import LevelSentence from "@/components/LevelSentence.svelte";
  import {
    Button,
    Card,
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
    LoadingRows,
    Notice,
    Page,
    Row,
    RowMenu,
    Section,
    Switch,
    scopeMeta,
  } from "@/design-system";
  import type { MarketplaceInfo, PluginInfo, PluginInstall } from "@/lib/ipc";
  import { relativeTime } from "@/lib/format";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { runner } from "@/stores/runner.svelte";
  import { session } from "@/stores/session.svelte";
  import InstallQuestion from "./InstallQuestion.svelte";
  import {
    type InstallQuestion as Question,
    type Level,
    contentsSummary,
    copyTarget,
    decidedAbove,
    installLabel,
    installQuestion,
    isInstalledAt,
    levelLabels,
    lockedReason,
    pluginCommand,
    searchCatalog,
  } from "./model";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const query = $derived({ environment: session.environment, projectRoot: project?.path ?? null });
  const plugins = useCommand("plugins_list", () => query, { enabled: () => !projects.isPending });
  const settings = useCommand("settings_overview", () => query, { enabled: () => !projects.isPending });
  const catalog = useCommand("plugins_catalog", () => query, { enabled: () => !projects.isPending });

  // Without a project there is only your own level.
  let chosenLevel = $state<Level>("user");
  const chosen = $derived<Level>(project ? chosenLevel : "user");
  const levelLayer = $derived(settings.data?.layers.find((layer) => layer.scope === chosen));
  // Said under the sentence when the chosen file cannot be written.
  const levelNote = $derived(levelLayer && !levelLayer.writable ? `Plugins cannot be turned on or off here. ${levelLayer.readOnlyReason ?? "That settings file cannot be changed here."}` : false);
  const where = (copy: PluginInstall) => ` for ${levelLabels[copy.scope]}${copy.projectRoot ? ` in ${copy.projectRoot}` : ""}`;

  const shown = 50;
  let search = $state("");
  const matches = $derived(searchCatalog(catalog.data?.plugins ?? [], search));

  function contents(plugin: PluginInfo): string {
    const parts: string[] = [];
    if (plugin.skills > 0) parts.push(`${plugin.skills} ${plugin.skills === 1 ? "skill" : "skills"}`);
    if (plugin.agents > 0) parts.push(`${plugin.agents} ${plugin.agents === 1 ? "agent" : "agents"}`);
    if (plugin.commands > 0) parts.push(`${plugin.commands} ${plugin.commands === 1 ? "command" : "commands"}`);
    if (plugin.hasHooks) parts.push("hooks");
    if (plugin.hasMcpServers) parts.push("MCP servers");
    return parts.join(", ");
  }

  async function setEnabled(plugin: PluginInfo, enabled: boolean) {
    if (!levelLayer) return;
    await changes.apply(
      { file: levelLayer.file, baseRevision: levelLayer.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "set", path: ["enabledPlugins", plugin.id], value: enabled }] } },
      { feature: "plugins", summary: `Turned ${enabled ? "on" : "off"} the plugin "${plugin.name}" for ${levelLabels[chosen]}` },
    );
  }

  function run(title: string, action: "install" | "update" | "uninstall", id: string, scope: Level, folder: string | null | undefined) {
    const command = pluginCommand(action, id, scope, folder);
    // Installing is only ever run from the question below, which is the agreement the backend asks for.
    return runner.run(title, command.args, { cwd: command.cwd, confirmed: action === "install" });
  }

  let asking = $state<(Question & { scope: Level; folder: string | undefined; typed: boolean }) | null>(null);

  /** Every way of installing comes here first. */
  function ask(id: string, scope: Level = chosen, typed = false) {
    asking = { ...installQuestion(id, catalog.data?.plugins ?? []), scope, folder: project?.path, typed };
  }

  async function install() {
    const agreed = asking;
    if (!agreed) return;
    asking = null;
    // The question gives the focus back as it goes. The run's window opens
    // after that, so that closing it returns there too.
    await tick();
    const installed = await run(`Installing ${agreed.id}`, "install", agreed.id, agreed.scope, agreed.folder);
    if (installed && agreed.typed) installId = "";
  }

  let installId = $state("");
  let marketplaceSource = $state("");

  function installTyped() {
    const id = installId.trim();
    if (id) ask(id, chosen, true);
  }

  async function addMarketplace() {
    const source = marketplaceSource.trim();
    if (!source) return;
    if (await runner.run(`Adding the marketplace ${source}`, ["plugin", "marketplace", "add", source])) marketplaceSource = "";
  }

  let removing = $state<{ plugin: PluginInfo; install: PluginInstall } | null>(null);
  let removingMarketplace = $state<MarketplaceInfo | null>(null);
</script>

<Page title="Plugins" description="Bundles of skills, agents, hooks and MCP servers. Claude Code installs them; turning one on or off is a setting.">
  {#snippet level()}
    <LevelSentence value={chosen} scopes={["user", "project", "local"]} lead="Install, and turn on or off, for" note={levelNote} onchange={(next) => (chosenLevel = next as Level)} />
  {/snippet}

  {#if plugins.isPending}
    <LoadingRows rows={4} label="Loading plugins" />
  {:else if plugins.error}
    <ErrorState message={plugins.error.message} detail={plugins.error.detail} onretry={() => plugins.refetch()} />
  {:else if plugins.data}
    {#each plugins.data.notes as note (note)}<Notice tone="info">{note}</Notice>{/each}

    <Section title="Installed" count={plugins.data.plugins.length}>
      {#each plugins.data.missing as missing (missing.id)}
        {const scope = $derived(missing.scope)}
        {#snippet install()}
          {#if scope !== "managed"}
            <Button variant="outline" size="sm" disabled={runner.busy} onclick={() => ask(missing.id, scope)}>Install it</Button>
          {/if}
        {/snippet}
        <div role="alert">
          <Row
            title={`"${missing.id}" is turned on but not installed`}
            description={`Settings for ${levelLabels[scope]} turn it on, but there is no installed copy${project ? " for this project" : ""}, so it does nothing.`}
            control={scope !== "managed" ? install : undefined}
          >
            {#snippet leading()}<span class="rounded-pill bg-warning mt-1.5 size-[calc(var(--spacing)*1.75)]" aria-hidden="true"></span>{/snippet}
          </Row>
        </div>
      {/each}
      {#if plugins.data.plugins.length === 0}
        <EmptyState icon={Blocks} title="No plugins installed" description="Install one below by its name and marketplace, for example formatter@claude-plugins-official." />
      {/if}
      {#each plugins.data.plugins as plugin (plugin.id)}
        {const above = $derived(decidedAbove(plugin, chosen))}
        {const only = $derived(plugin.installs.length === 1 ? plugin.installs[0] : undefined)}
        {#snippet facts()}
          <code class="text-fg-subtle text-xs break-all">{plugin.marketplace || "no marketplace"}</code>
          {#if plugin.version}<code class="text-fg-subtle text-xs">{plugin.version}</code>{/if}
          {#if contents(plugin)}<span class="text-fg-muted text-xs">{contents(plugin)}</span>{/if}
          {#if plugin.versions}
            <span class="text-fg-muted text-xs break-all">
              {plugin.versions.length > 0 ? `On, for these versions: ${plugin.versions.join(", ")}` : "On, with an empty list of versions"}
            </span>
          {/if}
          {#if plugin.lastUpdated}<span class="text-fg-subtle text-xs">updated {relativeTime(plugin.lastUpdated)}</span>{/if}
          {#if only}<span class="text-fg-subtle text-xs break-all">{installLabel(only)}</span>{/if}
          {#if plugin.elsewhere}<Chip tone="warning" title={`${plugin.installPath} names another computer. Looking would sign you in there, so ClaudeCodeToys does not.`}>On another computer, not checked</Chip>{:else if !plugin.present}<Chip tone="danger" title={`Expected at ${plugin.installPath}`}>Files missing</Chip>{/if}
          {#if above}
            <Chip tone="warning" class="whitespace-normal" title="A higher-priority settings file decides this, so the switch here may not change the result">
              Turned {above.enabled ? "on" : "off"} in {scopeMeta[above.scope].label.toLowerCase()} settings
            </Chip>
          {/if}
        {/snippet}
        {#snippet toggle()}
          <span class="text-fg-muted text-xs" aria-hidden="true">{plugin.enabled !== false ? "On" : "Off"}</span>
          <Switch
            aria-label={`Turn ${plugin.name} on or off`}
            bind:checked={() => plugin.enabled !== false, (checked) => void setEnabled(plugin, checked)}
            disabled={!levelLayer?.writable || changes.busy}
          />
        {/snippet}
        {#snippet more()}
          {#if only}{@render actions(plugin, only, `More for ${plugin.name}`)}{/if}
        {/snippet}
        {#snippet copies()}
          {#if only}
            <p class="text-fg-muted text-xs">{lockedReason(only)}</p>
          {:else}
            <ul class="flex flex-col gap-1" aria-label={`Installed copies of ${plugin.name}`}>
              {#each plugin.installs as copy (`${copy.scope} ${copy.projectPath ?? ""}`)}
                <li class="flex items-center justify-between gap-2">
                  <span class="text-fg-muted min-w-0 text-xs wrap-anywhere">
                    {installLabel(copy)}{copy.version ? `, version ${copy.version}` : ""}{copy.automatic ? ", added because another plugin needs it" : ""}
                    {#if lockedReason(copy)}<span class="block">{lockedReason(copy)}</span>{/if}
                  </span>
                  {#if !lockedReason(copy)}{@render actions(plugin, copy, `More for ${plugin.name}${where(copy)}`)}{/if}
                </li>
              {/each}
            </ul>
          {/if}
        {/snippet}
        <Row
          title={plugin.name}
          description={plugin.description ?? undefined}
          muted={plugin.enabled === false}
          meta={facts}
          control={toggle}
          menu={only && !lockedReason(only) ? more : undefined}
          below={only && !lockedReason(only) ? undefined : copies}
        />
      {/each}
    </Section>

    <Section title="Browse marketplaces" count={catalog.data?.plugins.length ?? 0} description="What the marketplaces you added offer. Plugins can run commands and add tools, so install only what you trust.">
      {#if catalog.isPending}
        <LoadingRows rows={2} label="Loading the marketplaces" />
      {:else if catalog.error}
        <ErrorState message={catalog.error.message} detail={catalog.error.detail} onretry={() => catalog.refetch()} />
      {:else if catalog.data}
        <div class="px-row-x py-row-y">
          <Input bind:value={search} type="search" placeholder="Search by name, purpose or content" aria-label="Search marketplace plugins" autocomplete="off" />
        </div>
        {#each catalog.data.notes as note (note)}<p class="text-fg-muted px-row-x py-row-y text-xs">{note}</p>{/each}
        {#if matches.length === 0}
          <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">
            {catalog.data.plugins.length === 0 ? "No marketplace lists a plugin yet. Add one below, or refresh it." : "Nothing matches that search."}
          </p>
        {/if}
        {#each matches.slice(0, shown) as entry (entry.id)}
          {const installed = $derived(isInstalledAt(plugins.data?.plugins ?? [], entry.id, chosen))}
          {#snippet facts()}
            <code class="text-fg-subtle text-xs break-all">{entry.marketplace}</code>
            {#if entry.version}<code class="text-fg-subtle text-xs">{entry.version}</code>{/if}
            {#if entry.category}<span class="text-fg-subtle text-xs">{entry.category}</span>{/if}
            {#if entry.author}<span class="text-fg-subtle text-xs">by {entry.author}</span>{/if}
            {#if contentsSummary(entry)}<span class="text-fg-muted text-xs">{contentsSummary(entry)}</span>{/if}
            {#if !entry.downloaded}<span class="text-fg-subtle text-xs">Downloaded when installed, so its full contents are not known yet</span>{/if}
            {#if entry.dependencies.length > 0}<span class="text-fg-muted text-xs">Also needs: {entry.dependencies.join(", ")}</span>{/if}
          {/snippet}
          {#snippet offer()}
            {#if installed}
              <Chip tone="success">Installed</Chip>
            {:else}
              <Button variant="outline" size="sm" aria-label={`Install ${entry.name}`} disabled={runner.busy} onclick={() => ask(entry.id)}>Install</Button>
            {/if}
          {/snippet}
          <Row title={entry.name} description={entry.description ?? undefined} meta={facts} control={offer} />
        {/each}
        {#if matches.length > shown}
          <p class="text-fg-muted px-row-x py-row-y text-xs">Showing {shown} of {matches.length}. Search to narrow the list.</p>
        {/if}
      {/if}
    </Section>

    <Section title="Install a plugin" description="Claude Code downloads it from a marketplace you have added. You will see the command's output." plain>
      <Card>
        <form
          class="flex flex-wrap gap-2"
          onsubmit={(event) => {
            event.preventDefault();
            installTyped();
          }}
        >
          <Input bind:value={installId} placeholder="plugin-name@marketplace-name" aria-label="Plugin to install" spellcheck={false} autocomplete="off" class="min-w-52 flex-1 font-mono text-xs" />
          <Button type="submit" variant="outline" disabled={!installId.trim() || runner.busy}>Install</Button>
        </form>
        <p class="text-fg-muted mt-2.5 text-xs">Plugins can run commands and add tools. Install only from sources you trust.</p>
      </Card>
    </Section>

    <Section title="Marketplaces" count={plugins.data.marketplaces.length} description="Catalogues that plugins are installed from.">
      {#if plugins.data.marketplaces.length === 0}
        <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">No marketplaces are known yet.</p>
      {/if}
      {#each plugins.data.marketplaces as marketplace (marketplace.name)}
        {#snippet facts()}
          <span class="text-fg-subtle text-xs">{marketplace.installedPlugins} installed</span>
          {#if marketplace.lastUpdated}<span class="text-fg-subtle text-xs">refreshed {relativeTime(marketplace.lastUpdated)}</span>{/if}
        {/snippet}
        {#snippet more()}
          <RowMenu
            label={`More for the marketplace ${marketplace.name}`}
            disabled={runner.busy}
            items={[
              { label: "Refresh", onselect: () => void runner.run(`Refreshing ${marketplace.name}`, ["plugin", "marketplace", "update", marketplace.name]) },
              { label: "Remove", danger: true, onselect: () => (removingMarketplace = marketplace) },
            ]}
          />
        {/snippet}
        <Row title={marketplace.name} code={marketplace.source} meta={facts} menu={more} />
      {/each}
      <div class="px-row-x py-row-y">
        <form
          class="flex flex-wrap gap-2"
          onsubmit={(event) => {
            event.preventDefault();
            void addMarketplace();
          }}
        >
          <Input bind:value={marketplaceSource} placeholder="owner/repository, a URL or a folder" aria-label="Marketplace to add" spellcheck={false} autocomplete="off" class="min-w-52 flex-1 font-mono text-xs" />
          <Button type="submit" variant="outline" disabled={!marketplaceSource.trim() || runner.busy}>Add marketplace</Button>
        </form>
        <p class="text-fg-muted mt-2.5 text-xs">Whoever publishes a marketplace decides what its plugins contain, now and in later versions. Add only one you trust.</p>
      </div>
    </Section>
  {/if}
</Page>

<!-- What can be done with one installed copy. -->
{#snippet actions(plugin: PluginInfo, copy: PluginInstall, label: string)}
  <RowMenu
    {label}
    disabled={runner.busy}
    items={[
      { label: "Update", onselect: () => void run(`Updating ${plugin.name}`, "update", plugin.id, copy.scope as Level, copy.projectRoot) },
      { label: "Uninstall", danger: true, onselect: () => (removing = { plugin, install: copy }) },
    ]}
  />
{/snippet}

{#if asking}
  <InstallQuestion
    question={asking}
    target={asking.scope === "user" ? levelLabels.user : `${levelLabels[asking.scope]} (${asking.folder})`}
    oninstall={() => void install()}
    oncancel={() => (asking = null)}
  />
{/if}

<Dialog open={removing !== null} onOpenChange={(open) => !open && (removing = null)}>
  <DialogContent class="sm:max-w-md">
    <DialogHeader>
      <DialogTitle>Uninstall "{removing?.plugin.name}"?</DialogTitle>
      <DialogDescription>
        Claude Code removes the copy installed for {removing ? copyTarget(removing.install) : ""}, and what it added there. You can install it again later.
      </DialogDescription>
    </DialogHeader>
    <DialogFooter>
      <Button variant="outline" onclick={() => (removing = null)}>Keep it</Button>
      <Button
        variant="destructive"
        onclick={() => {
          const target = removing;
          removing = null;
          if (target) {
            const { plugin, install: copy } = target;
            void run(`Uninstalling ${plugin.name}`, "uninstall", plugin.id, copy.scope as Level, copy.projectRoot);
          }
        }}
      >
        Uninstall
      </Button>
    </DialogFooter>
  </DialogContent>
</Dialog>

<Dialog open={removingMarketplace !== null} onOpenChange={(open) => !open && (removingMarketplace = null)}>
  <DialogContent class="sm:max-w-md">
    <DialogHeader>
      <DialogTitle>Remove the marketplace "{removingMarketplace?.name}"?</DialogTitle>
      <DialogDescription>
        {#if removingMarketplace && removingMarketplace.installedPlugins > 0}
          {removingMarketplace.installedPlugins} installed {removingMarketplace.installedPlugins === 1 ? "plugin comes" : "plugins come"} from it and will no longer update.
        {:else}
          Nothing installed comes from it.
        {/if}
      </DialogDescription>
    </DialogHeader>
    <DialogFooter>
      <Button variant="outline" onclick={() => (removingMarketplace = null)}>Keep it</Button>
      <Button
        variant="destructive"
        onclick={() => {
          const marketplace = removingMarketplace;
          removingMarketplace = null;
          if (marketplace) void runner.run(`Removing ${marketplace.name}`, ["plugin", "marketplace", "remove", marketplace.name]);
        }}
      >
        Remove
      </Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
