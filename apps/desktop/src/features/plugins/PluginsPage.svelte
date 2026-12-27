<script lang="ts">
  import Blocks from "@lucide/svelte/icons/blocks";
  import Download from "@lucide/svelte/icons/download";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash2 from "@lucide/svelte/icons/trash-2";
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
    LoadingRows,
    Notice,
    Page,
    Row,
    Section,
    Switch,
    scopeMeta,
  } from "@/design-system";
  import type { MarketplaceInfo, PluginInfo } from "@/lib/ipc";
  import { relativeTime } from "@/lib/format";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { runner } from "@/stores/runner.svelte";
  import { session } from "@/stores/session.svelte";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const query = $derived({ environment: session.environment, projectRoot: project?.path ?? null });
  const plugins = useCommand("plugins_list", () => query, { enabled: () => !projects.isPending });
  const settings = useCommand("settings_overview", () => query, { enabled: () => !projects.isPending });
  const userLayer = $derived(settings.data?.layers.find((layer) => layer.scope === "user"));

  function contents(plugin: PluginInfo): string {
    const parts: string[] = [];
    if (plugin.skills > 0) parts.push(`${plugin.skills} ${plugin.skills === 1 ? "skill" : "skills"}`);
    if (plugin.agents > 0) parts.push(`${plugin.agents} ${plugin.agents === 1 ? "agent" : "agents"}`);
    if (plugin.commands > 0) parts.push(`${plugin.commands} ${plugin.commands === 1 ? "command" : "commands"}`);
    if (plugin.hasHooks) parts.push("hooks");
    if (plugin.hasMcpServers) parts.push("MCP servers");
    return parts.join(", ");
  }

  /** Whether your own (user) setting is what decides the plugin's state. */
  function decidedElsewhere(plugin: PluginInfo) {
    return plugin.enablement.filter((entry) => entry.scope !== "user").at(-1);
  }

  async function setEnabled(plugin: PluginInfo, enabled: boolean) {
    if (!userLayer) return;
    await changes.apply(
      { file: userLayer.file, baseRevision: userLayer.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "set", path: ["enabledPlugins", plugin.id], value: enabled }] } },
      { feature: "plugins", summary: `Turned ${enabled ? "on" : "off"} the plugin "${plugin.name}"` },
    );
  }

  let installId = $state("");
  let marketplaceSource = $state("");

  async function install() {
    const id = installId.trim();
    if (!id) return;
    if (await runner.run(`Installing ${id}`, ["plugin", "install", id, "-s", "user"])) installId = "";
  }

  async function addMarketplace() {
    const source = marketplaceSource.trim();
    if (!source) return;
    if (await runner.run(`Adding the marketplace ${source}`, ["plugin", "marketplace", "add", source])) marketplaceSource = "";
  }

  let removingPlugin = $state<PluginInfo | null>(null);
  let removingMarketplace = $state<MarketplaceInfo | null>(null);
</script>

<Page
  title="Plugins"
  description="Plugins bundle skills, agents, hooks and MCP servers. Claude Code installs and updates them; turning one on or off is a setting."
>
  {#if plugins.isPending}
    <LoadingRows rows={4} label="Loading plugins" />
  {:else if plugins.error}
    <ErrorState message={plugins.error.message} detail={plugins.error.detail} onretry={() => plugins.refetch()} />
  {:else if plugins.data}
    {#if userLayer && !userLayer.writable}
      <Notice tone="info" title="Plugins cannot be turned on or off here">{userLayer.readOnlyReason ?? "Your user settings file cannot be changed here."}</Notice>
    {/if}
    {#each plugins.data.notes as note (note)}<Notice tone="info">{note}</Notice>{/each}
    {#each plugins.data.missing as id (id)}
      <Notice tone="warning" title={`"${id}" is turned on but not installed`}>
        Settings turn it on, but there is no installed copy, so it does nothing.
        {#snippet actions()}
          <Button variant="outline" size="sm" disabled={runner.busy} onclick={() => runner.run(`Installing ${id}`, ["plugin", "install", id, "-s", "user"])}>Install it</Button>
        {/snippet}
      </Notice>
    {/each}

    <Section title="Installed">
      {#snippet aside()}<span class="text-fg-subtle text-xs tabular-nums">{plugins.data.plugins.length}</span>{/snippet}
      {#if plugins.data.plugins.length === 0}
        <EmptyState icon={Blocks} title="No plugins installed" description="Install one below by its name and marketplace, for example formatter@claude-plugins-official." />
      {/if}
      {#each plugins.data.plugins as plugin (plugin.id)}
        {const elsewhere = $derived(decidedElsewhere(plugin))}
        <Row title={plugin.name} description={plugin.description ?? undefined} muted={plugin.enabled === false}>
          {#snippet meta()}
            <Chip mono>{plugin.marketplace || "no marketplace"}</Chip>
            {#if plugin.version}<Chip mono>{plugin.version}</Chip>{/if}
            {#if contents(plugin)}<span class="text-fg-muted text-xs">{contents(plugin)}</span>{/if}
            {#if plugin.lastUpdated}<span class="text-fg-subtle text-xs">updated {relativeTime(plugin.lastUpdated)}</span>{/if}
            {#if !plugin.present}<Chip tone="danger" title={`Expected at ${plugin.installPath}`}>Files missing</Chip>{/if}
            {#if elsewhere}
              <Chip tone="warning" title="A higher-priority settings file decides this, so the switch here may not change the result">
                Turned {elsewhere.enabled ? "on" : "off"} in {scopeMeta[elsewhere.scope].label.toLowerCase()} settings
              </Chip>
            {/if}
          {/snippet}
          {#snippet control()}
            <Switch
              aria-label={`Turn ${plugin.name} on or off`}
              bind:checked={() => plugin.enabled !== false, (checked) => void setEnabled(plugin, checked)}
              disabled={!userLayer?.writable || changes.busy}
            />
            <Button variant="ghost" size="icon-sm" aria-label={`Update ${plugin.name}`} disabled={runner.busy} onclick={() => runner.run(`Updating ${plugin.name}`, ["plugin", "update", plugin.id])}>
              <RefreshCw />
            </Button>
            <Button variant="ghost" size="icon-sm" aria-label={`Uninstall ${plugin.name}`} disabled={runner.busy} onclick={() => (removingPlugin = plugin)}><Trash2 /></Button>
          {/snippet}
        </Row>
      {/each}
    </Section>

    <Section title="Install a plugin" description="Claude Code downloads it from a marketplace you have added. You will see the command's output." plain>
      <form
        class="flex gap-2"
        onsubmit={(event) => {
          event.preventDefault();
          void install();
        }}
      >
        <Input bind:value={installId} placeholder="plugin-name@marketplace-name" aria-label="Plugin to install" spellcheck={false} autocomplete="off" class="flex-1 font-mono text-xs" />
        <Button type="submit" disabled={!installId.trim() || runner.busy}><Download /> Install</Button>
      </form>
      <p class="text-fg-muted text-xs">Plugins can run commands and add tools. Install only from sources you trust.</p>
    </Section>

    <Section title="Marketplaces" description="Catalogues that plugins are installed from.">
      {#if plugins.data.marketplaces.length === 0}
        <p class="text-fg-subtle px-4 py-3">No marketplaces are known yet.</p>
      {/if}
      {#each plugins.data.marketplaces as marketplace (marketplace.name)}
        <Row title={marketplace.name}>
          {#snippet meta()}
            <code class="text-fg-muted text-xs break-all">{marketplace.source}</code>
            <span class="text-fg-subtle text-xs">{marketplace.installedPlugins} installed</span>
            {#if marketplace.lastUpdated}<span class="text-fg-subtle text-xs">refreshed {relativeTime(marketplace.lastUpdated)}</span>{/if}
          {/snippet}
          {#snippet control()}
            <Button variant="ghost" size="sm" disabled={runner.busy} onclick={() => runner.run(`Refreshing ${marketplace.name}`, ["plugin", "marketplace", "update", marketplace.name])}>
              <RefreshCw /> Refresh
            </Button>
            <Button variant="ghost" size="icon-sm" aria-label={`Remove the marketplace ${marketplace.name}`} disabled={runner.busy} onclick={() => (removingMarketplace = marketplace)}><Trash2 /></Button>
          {/snippet}
        </Row>
      {/each}
      <form
        class="flex gap-2 p-4"
        onsubmit={(event) => {
          event.preventDefault();
          void addMarketplace();
        }}
      >
        <Input bind:value={marketplaceSource} placeholder="owner/repository, a URL or a folder" aria-label="Marketplace to add" spellcheck={false} autocomplete="off" class="flex-1 font-mono text-xs" />
        <Button type="submit" variant="outline" disabled={!marketplaceSource.trim() || runner.busy}>Add marketplace</Button>
      </form>
    </Section>
  {/if}
</Page>

<Dialog open={removingPlugin !== null} onOpenChange={(open) => !open && (removingPlugin = null)}>
  <DialogContent class="sm:max-w-md">
    <DialogHeader>
      <DialogTitle>Uninstall "{removingPlugin?.name}"?</DialogTitle>
      <DialogDescription>Claude Code removes the plugin and everything it added. You can install it again later.</DialogDescription>
    </DialogHeader>
    <DialogFooter>
      <Button variant="outline" onclick={() => (removingPlugin = null)}>Keep it</Button>
      <Button
        variant="destructive"
        onclick={() => {
          const plugin = removingPlugin;
          removingPlugin = null;
          if (plugin) void runner.run(`Uninstalling ${plugin.name}`, ["plugin", "uninstall", plugin.id]);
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
