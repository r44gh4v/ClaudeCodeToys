<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { tick } from "svelte";
  import BrokenFile from "@/components/BrokenFile.svelte";
  import LevelSentence from "@/components/LevelSentence.svelte";
  import NoteLine from "@/components/NoteLine.svelte";
  import QuietState from "@/components/QuietState.svelte";
  import { shortProject } from "@/components/levels";
  import { brokenFiles } from "@/components/settings/model";
  import {
    Button,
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
    LoadingRows,
    Page,
    Row,
    RowMenu,
    Section,
    Switch,
    scopeSentence,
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
  // Which plugins are on is read from the settings files, so one left out is named.
  const unreadSettings = $derived(settings.data ? brokenFiles(settings.data, "effective") : []);
  // A list that cannot be read is not an empty one.
  const unread = (notes: readonly string[] | undefined, list: string) => notes?.some((note) => note.includes(`list of ${list} could not be read`)) ?? false;
  const installedUnknown = $derived(unread(plugins.data?.notes, "installed plugins"));
  const marketplacesUnknown = $derived(unread(catalog.data?.notes, "marketplaces"));
  const UNKNOWN = "Not known until the file is fixed.";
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

  /** A level in the words of the level sentence, with the chosen project's name. */
  const sentence = (scope: PluginInstall["scope"]) => scopeSentence(scope, shortProject(project?.name) ?? "this project");

  // A copy whose menu has nothing to offer keeps the menu's place, so that the switches stand under each other.
  const anyMenu = $derived(plugins.data?.plugins.some((plugin) => plugin.installs.length === 1 && !lockedReason(plugin.installs[0]!)) ?? false);

  // Which descriptions do not fit their one line, and so are repeated in full in the details.
  let cut = $state<Record<string, boolean>>({});
  const watchCut = (key: string) => (line: HTMLElement) => {
    const check = () => (cut[key] = line.scrollWidth > line.clientWidth);
    check();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(check);
    observer.observe(line);
    return () => observer.disconnect();
  };

  // Which rows show their details, and the box for installing by name.
  let opened = $state<Record<string, boolean>>({});
  let byName = $state(false);

  let removing = $state<{ plugin: PluginInfo; install: PluginInstall } | null>(null);
  let removingMarketplace = $state<MarketplaceInfo | null>(null);
</script>

<!-- A description on one line; one that does not fit stands in full in the row's details. -->
{#snippet oneLine(key: string, text: string, muted: boolean)}
  <span class={["-mt-0.75 block max-w-[68ch] min-w-0 basis-full truncate text-xs", muted ? "text-fg-subtle" : "text-fg-muted"]} {@attach watchCut(key)}>{text}</span>
{/snippet}

<!-- The place of a menu that has nothing to offer. -->
{#snippet noMenu()}<span class="size-control-sm" aria-hidden="true"></span>{/snippet}

<!-- What "Install by name" opens. -->
{#snippet installForm()}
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
{/snippet}

<Page title="Plugins" description="Add-on packs with skills, agents, hooks and servers.">
  {#snippet level()}
    <LevelSentence value={chosen} scopes={["user", "project", "local"]} lead="Install and switch plugins for" note={levelNote} onchange={(next) => (chosenLevel = next as Level)} />
  {/snippet}

  {#if plugins.isPending}
    <LoadingRows rows={4} label="Loading plugins" titled />
  {:else if plugins.error}
    <ErrorState message={plugins.error.message} detail={plugins.error.detail} onretry={() => plugins.refetch()} />
  {:else if plugins.data}
    <BrokenFile files={unreadSettings} />
    {#each plugins.data.notes as note (note)}<NoteLine text={note} warning={note.includes("could not be read")} />{/each}

    <Section title="Installed" count={installedUnknown ? undefined : plugins.data.plugins.length + plugins.data.missing.length}>
      {#each plugins.data.missing as missing (missing.id)}
        {const scope = $derived(missing.scope)}
        {const name = $derived(missing.id.slice(0, missing.id.lastIndexOf("@")) || missing.id)}
        {const key = $derived(`missing:${missing.id}`)}
        {#snippet full()}
          <DetailList>
            <dt>Full name</dt>
            <dd><code class="break-all">{missing.id}</code></dd>
          </DetailList>
        {/snippet}
        {#snippet install()}
          {#if scope !== "managed"}
            <Button variant="outline" disabled={runner.busy} onclick={() => ask(missing.id, scope)}>Install it</Button>
          {/if}
        {/snippet}
        <div role="alert">
          <Row
            title={`${name} is not installed`}
            description={scope === "managed" ? "Your organisation turns it on." : `Turned on for ${sentence(scope)}.`}
            control={scope !== "managed" ? install : undefined}
            menu={anyMenu ? noMenu : undefined}
            details={full}
            open={opened[key] ?? false}
            onopenchange={(open) => (opened[key] = open)}
          mark="warning"
        />
        </div>
      {/each}
      {#if plugins.data.plugins.length === 0}
        <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">{installedUnknown ? UNKNOWN : "No plugins installed yet."}</p>
      {/if}
      {#each plugins.data.plugins as plugin (plugin.id)}
        {const above = $derived(decidedAbove(plugin, chosen))}
        {const only = $derived(plugin.installs.length === 1 ? plugin.installs[0] : undefined)}
        {const key = $derived(`installed:${plugin.id}`)}
        {const flagged = $derived(plugin.elsewhere || !plugin.present || above !== undefined || Boolean(plugin.versions))}
        {#snippet facts()}
          {#if plugin.description}{@render oneLine(key, plugin.description, plugin.enabled === false)}{/if}
          {#if plugin.elsewhere}
            <QuietState title={`${plugin.installPath} names another computer. Looking would sign you in there, so ClaudeCodeToys does not.`}>On another computer, not checked</QuietState>
          {:else if !plugin.present}
            <Chip tone="danger" title={`Expected at ${plugin.installPath}`}>Files missing</Chip>
          {/if}
          {#if above}
            <QuietState class="whitespace-normal" title="A higher-priority settings file decides this, so the switch here may not change the result">
              {above.enabled ? "On" : "Off"} for {sentence(above.scope)}
            </QuietState>
          {/if}
          {#if plugin.versions}<QuietState>Needs a certain version</QuietState>{/if}
        {/snippet}
        {#snippet toggle()}
          <span class="text-fg-muted text-xs" aria-hidden="true">{plugin.enabled !== false ? "On" : "Off"}</span>
          <Switch
            aria-label={`Turn ${plugin.name} on or off`}
            bind:checked={() => plugin.enabled !== false, (checked) => void setEnabled(plugin, checked)}
            disabled={!levelLayer?.writable || Boolean(levelLayer.parseProblem) || changes.busy}
          />
        {/snippet}
        {#snippet more()}
          {#if only}{@render actions(plugin, only, `More for ${plugin.name}`)}{/if}
        {/snippet}
        {#snippet about()}
          <DetailList>
            {#if plugin.description && cut[key]}
              <dt>What it does</dt>
              <dd class="wrap-anywhere">{plugin.description}</dd>
            {/if}
            <dt>Marketplace</dt>
            <dd>{#if plugin.marketplace}<code class="break-all">{plugin.marketplace}</code>{:else}None{/if}</dd>
            {#if plugin.version}
              <dt>Version</dt>
              <dd><code class="break-all">{plugin.version}</code></dd>
            {/if}
            {#if contents(plugin)}
              <dt>Contains</dt>
              <dd>{contents(plugin)}</dd>
            {/if}
            {#if plugin.versions}
              <dt>Turned on for</dt>
              <dd class="break-all">
                {plugin.versions.length > 0 ? `On, for these versions: ${plugin.versions.join(", ")}` : "On, with an empty list of versions"}
              </dd>
            {/if}
            {#if plugin.lastUpdated}
              <dt>Updated</dt>
              <dd>{relativeTime(plugin.lastUpdated)}</dd>
            {/if}
            {#if plugin.elsewhere || !plugin.present}
              <dt>Expected at</dt>
              <dd><code class="break-all">{plugin.installPath}</code></dd>
            {/if}
            <dt>Installed for</dt>
            <dd>
              {#if only}
                <span class="wrap-anywhere">{copyTarget(only)}</span>
                {#if lockedReason(only)}<p class="text-fg-muted basis-full text-xs wrap-anywhere">{lockedReason(only)}</p>{/if}
              {:else}
                <ul class="flex flex-col gap-1" aria-label={`Installed copies of ${plugin.name}`}>
                  {#each plugin.installs as copy (`${copy.scope} ${copy.projectPath ?? ""}`)}
                    <li class="flex items-center justify-between gap-2">
                      <span class="min-w-0 wrap-anywhere">
                        {copyTarget(copy)}{copy.version ? `, version ${copy.version}` : ""}{copy.automatic ? ", added because another plugin needs it" : ""}
                        {#if lockedReason(copy)}<span class="text-fg-muted block text-xs">{lockedReason(copy)}</span>{/if}
                      </span>
                      {#if !lockedReason(copy)}{@render actions(plugin, copy, `More for ${plugin.name}${where(copy)}`)}{/if}
                    </li>
                  {/each}
                </ul>
              {/if}
            </dd>
          </DetailList>
        {/snippet}
        {#snippet count()}{plugin.installs.length} copies{/snippet}
        <Row
          title={plugin.name}
          titleAside={plugin.installs.length > 1 ? count : undefined}
          muted={plugin.enabled === false}
          meta={plugin.description || flagged ? facts : undefined}
          control={toggle}
          menu={only && !lockedReason(only) ? more : anyMenu ? noMenu : undefined}
          details={about}
          open={opened[key] ?? false}
          onopenchange={(open) => (opened[key] = open)}
        />
      {/each}
    </Section>

    {#snippet finder()}
      {#if catalog.data && catalog.data.plugins.length > 0}
        <!-- Above the card, as the other search boxes are. -->
        <div class="relative">
          <Search class="text-fg-icon size-icon-sm pointer-events-none absolute top-1/2 left-3 -translate-y-1/2" aria-hidden="true" />
          <Input bind:value={search} type="search" placeholder="Search by name, purpose or content" aria-label="Search marketplace plugins" autocomplete="off" class="bg-surface w-full pl-9" />
        </div>
      {/if}
    {/snippet}
    <Section title="Browse marketplaces" count={catalog.data && catalog.data.plugins.length > 0 ? catalog.data.plugins.length : undefined} description="What the marketplaces you added offer." toolbar={finder}>
      {#if catalog.isPending}
        <LoadingRows rows={2} label="Loading the marketplaces" />
      {:else if catalog.error}
        <ErrorState message={catalog.error.message} detail={catalog.error.detail} onretry={() => catalog.refetch()} />
      {:else if catalog.data}
        {#each catalog.data.notes as note (note)}<p class="text-fg-muted px-row-x py-row-y text-xs">{note}</p>{/each}
        {#if matches.length === 0}
          <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">
            {#if marketplacesUnknown}
              {UNKNOWN}
            {:else}
              {catalog.data.plugins.length === 0 ? "No marketplace lists a plugin yet. Add one below, or refresh it." : "Nothing matches that search."}
            {/if}
          </p>
        {/if}
        {#each matches.slice(0, shown) as entry (entry.id)}
          {const installed = $derived(isInstalledAt(plugins.data?.plugins ?? [], entry.id, chosen))}
          {const key = $derived(`offered:${entry.id}`)}
          {#snippet facts()}
            {@render oneLine(key, entry.description ?? "", false)}
          {/snippet}
          {#snippet offer()}
            {#if installed}
              <Chip tone="success">Installed</Chip>
            {:else}
              <Button variant="outline" size="sm" aria-label={`Install ${entry.name}`} disabled={runner.busy} onclick={() => ask(entry.id)}>Install</Button>
            {/if}
          {/snippet}
          {#snippet about()}
            <DetailList>
              {#if entry.description && cut[key]}
                <dt>What it does</dt>
                <dd class="wrap-anywhere">{entry.description}</dd>
              {/if}
              <dt>Marketplace</dt>
              <dd><code class="break-all">{entry.marketplace}</code></dd>
              {#if entry.version}
                <dt>Version</dt>
                <dd><code class="break-all">{entry.version}</code></dd>
              {/if}
              {#if entry.category}
                <dt>Category</dt>
                <dd>{entry.category}</dd>
              {/if}
              {#if entry.author}
                <dt>Author</dt>
                <dd class="wrap-anywhere">{entry.author}</dd>
              {/if}
              {#if contentsSummary(entry)}
                <dt>Contains</dt>
                <dd class="wrap-anywhere">{contentsSummary(entry)}</dd>
              {/if}
              {#if entry.dependencies.length > 0}
                <dt>Also needs</dt>
                <dd class="wrap-anywhere">{entry.dependencies.join(", ")}</dd>
              {/if}
              <!-- Only said of one that is not here: an installed plugin's contents are known. -->
              {#if !entry.downloaded && !installed}
                <dt>Not yet known</dt>
                <dd>Its contents are not known until it is installed.</dd>
              {/if}
            </DetailList>
          {/snippet}
          <Row
            title={entry.name}
            meta={entry.description ? facts : undefined}
            control={offer}
            details={about}
            open={opened[key] ?? false}
            onopenchange={(open) => (opened[key] = open)}
          />
        {/each}
        {#if matches.length > shown}
          <p class="text-fg-muted px-row-x py-row-y text-xs">Showing {shown} of {matches.length}. Search to narrow the list.</p>
        {/if}
      {/if}
      <Row title="Install by name" description="For a plugin whose name you know. Claude Code downloads it from a marketplace you added." details={installForm} bind:open={byName} />
    </Section>

    <Section title="Marketplaces" count={marketplacesUnknown ? undefined : plugins.data.marketplaces.length} description="Catalogues that plugins are installed from.">
      {#if plugins.data.marketplaces.length === 0}
        <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">{marketplacesUnknown ? UNKNOWN : "No marketplaces are known yet."}</p>
      {/if}
      {#each plugins.data.marketplaces as marketplace (marketplace.name)}
        {#snippet facts()}
          <span class="text-fg-subtle -mt-0.75 block min-w-0 basis-full text-xs wrap-anywhere">
            <code>{marketplace.source}</code> · {marketplace.installedPlugins} installed{marketplace.lastUpdated ? ` · refreshed ${relativeTime(marketplace.lastUpdated)}` : ""}
          </span>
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
        <Row title={marketplace.name} meta={facts} menu={more} />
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
          <Button type="submit" disabled={!marketplaceSource.trim() || runner.busy}>Add marketplace</Button>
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
      <!-- A long name breaks as a whole, not at one of its hyphens. -->
      <DialogTitle>Remove the marketplace <span class="inline-block max-w-full wrap-anywhere">"{removingMarketplace?.name}"?</span></DialogTitle>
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
