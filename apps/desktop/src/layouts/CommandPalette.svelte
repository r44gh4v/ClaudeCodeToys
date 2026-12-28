<script lang="ts">
  import Eye from "@lucide/svelte/icons/eye";
  import EyeOff from "@lucide/svelte/icons/eye-off";
  import Moon from "@lucide/svelte/icons/moon";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import SlidersHorizontal from "@lucide/svelte/icons/sliders-horizontal";
  import SquareTerminal from "@lucide/svelte/icons/square-terminal";
  import Sun from "@lucide/svelte/icons/sun";
  import type { Component } from "svelte";
  import { toast } from "svelte-sonner";
  import KeyCombo from "@/components/KeyCombo.svelte";
  import { listedSettings, oldNames, rowWords } from "@/components/settings/model";
  import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandShortcut, Kbd } from "@/design-system";
  import { type DocKind, backend } from "@/lib/ipc";
  import { mergeOrder } from "@/lib/ordering";
  import { titleFromKey } from "@/lib/format";
  import { refreshAll, useCommand } from "@/lib/query";
  import { pageId, pages } from "@/navigation/pages";
  import { router } from "@/navigation/router.svelte";
  import { openProject, useProjects } from "@/stores/context.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";
  import { appearance } from "@/themes/appearance.svelte";
  import { type PaletteEntry, markMatch, searchPalette } from "./palette";

  let { open = $bindable(false) }: { open: boolean } = $props();

  interface Entry extends PaletteEntry {
    icon?: Component<{ class?: string }>;
    /** The label is a flag or a variable's name, shown in the code font. */
    code?: boolean;
    /** Marked at the right: shown here although the pages keep it out of sight. */
    advanced?: boolean;
    combo?: string | null;
    run: () => void;
  }

  // Pages in the sidebar's order. A page hidden from the sidebar is still here: search always reaches it.
  const orderedPages = $derived(
    mergeOrder(pages.map(pageId), preferences.sidebar.order).flatMap((id) => pages.find((page) => pageId(page) === id) ?? []),
  );
  const keys = $derived(new Map(preferences.bindings.map((binding) => [binding.action.id, binding.combo])));

  let query = $state("");
  // Nothing is fetched until the palette has been opened once.
  let everOpened = $state(false);
  $effect(() => {
    if (open) everOpened = true;
    else query = "";
  });
  const enabled = () => everOpened;

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const scoped = () => ({ environment: session.environment, projectRoot: project?.path ?? null });

  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting", "cli-option", "env-var"] }), {
    enabled,
    staleTime: 5 * 60_000,
  });
  const documents = useCommand("docs_list", () => ({ ...scoped(), kinds: ["skill", "command", "output-style", "agent", "memory", "rule"] }), { enabled });
  const servers = useCommand("mcp_list", scoped, { enabled });
  const hooks = useCommand("hooks_list", scoped, { enabled });
  const plugins = useCommand("plugins_list", scoped, { enabled });
  const profiles = useCommand("profiles_list", () => null, { enabled });

  const sources = $derived([
    { name: "Settings, launch options and variables", query: registry },
    { name: "Skills, agents and instructions", query: documents },
    { name: "MCP servers", query: servers },
    { name: "Hooks", query: hooks },
    { name: "Plugins", query: plugins },
    { name: "Projects", query: projects },
    { name: "Profiles", query: profiles },
  ]);
  const loading = $derived(sources.filter((source) => source.query.isPending).map((source) => source.name));
  const failed = $derived(sources.filter((source) => source.query.isError));

  function go(path: string, params?: Record<string, string>) {
    open = false;
    router.navigate(path, params);
  }

  async function rediscover() {
    open = false;
    const running = toast.loading("Reading what your Claude Code version offers…");
    try {
      const view = await backend.call("registry_refresh", { environment: session.environment, refresh: true });
      await refreshAll();
      toast.success(`Found ${view.entries.length} options, settings and variables`, { id: running });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Discovery failed.", { id: running });
    }
  }

  async function choose(id: string) {
    open = false;
    if (id !== session.projectId && !(await drafts.confirmLeave())) return;
    openProject(id);
    router.navigate("projects");
  }

  const documentPages: Record<DocKind, { group: string; page: string }> = {
    skill: { group: "Skills and commands", page: "skills" },
    command: { group: "Skills and commands", page: "skills" },
    "output-style": { group: "Skills and commands", page: "skills" },
    agent: { group: "Agents", page: "agents" },
    memory: { group: "Instructions", page: "instructions" },
    rule: { group: "Instructions", page: "instructions" },
  };

  const entries = $derived.by((): Entry[] => {
    const known = registry.data?.entries ?? [];
    const icon = (path: string) => pages.find((page) => page.path === path)?.icon;
    const modeLabel = `Switch to ${appearance.resolvedMode === "dark" ? "light" : "dark"} mode`;
    return [
      ...orderedPages.map((page) => ({
        id: `page:${page.path}`,
        group: "Go to",
        label: page.title,
        detail: page.summary,
        keywords: page.keywords,
        icon: page.icon,
        combo: keys.get(`go.${pageId(page)}`),
        run: () => go(page.path),
      })),
      {
        id: "action:mode",
        group: "Actions",
        label: modeLabel,
        keywords: "light dark mode appearance",
        icon: appearance.resolvedMode === "dark" ? Sun : Moon,
        combo: keys.get("theme.mode"),
        run: () => {
          appearance.update({ mode: appearance.resolvedMode === "dark" ? "light" : "dark" });
          open = false;
        },
      },
      {
        id: "action:advanced",
        group: "Actions",
        label: session.advanced ? "Hide advanced settings" : "Show advanced settings",
        keywords: "show advanced expert rare technical names more",
        icon: session.advanced ? EyeOff : Eye,
        run: () => {
          session.setAdvanced(!session.advanced);
          open = false;
          toast.success(session.advanced ? "Advanced settings are shown" : "Advanced settings are hidden");
        },
      },
      {
        id: "action:rediscover",
        group: "Actions",
        label: "Rediscover options from the installed Claude Code",
        keywords: "refresh flags settings registry",
        icon: RefreshCw,
        run: () => void rediscover(),
      },
      ...listedSettings(known).map((entry) => {
        const words = rowWords(entry);
        return {
          id: entry.id,
          group: "Settings",
          // The name the Claude settings page shows, with the key after it.
          label: entry.title ?? titleFromKey(entry.name),
          key: entry.name,
          // Found by, but not drawn: a row of search stays short.
          detail: words.description,
          keywords: [...oldNames(entry), words.longDescription ?? ""].join(" "),
          advanced: entry.advanced && !session.advanced,
          icon: SlidersHorizontal,
          run: () => go("settings", { key: entry.name }),
        };
      }),
      ...known
        .filter((entry) => entry.kind === "cli-option" && entry.commandPath.length === 0 && entry.name !== "--help")
        .map((entry) => ({
          id: entry.id,
          group: "Launch options",
          label: entry.name,
          detail: entry.description,
          keywords: entry.aliases.join(" "),
          icon: SquareTerminal,
          code: true,
          run: () => go("launch", { q: entry.name }),
        })),
      ...(documents.data?.items ?? []).map((item) => ({
        id: `doc:${item.kind}:${item.file.path}`,
        group: documentPages[item.kind].group,
        label: item.name,
        detail: item.description,
        keywords: item.kind,
        icon: icon(documentPages[item.kind].page),
        run: () => go(documentPages[item.kind].page, { file: item.file.path }),
      })),
      ...(servers.data?.servers ?? []).map((server) => ({
        id: `mcp:${server.scope}:${server.name}`,
        group: "MCP servers",
        label: server.name,
        detail: `${server.transport} server`,
        keywords: "mcp",
        icon: icon("mcp"),
        run: () => go("mcp"),
      })),
      ...(hooks.data?.hooks ?? []).map((hook, index) => ({
        id: `hook:${index}`,
        group: "Hooks",
        label: hook.matcher ? `${hook.event} (${hook.matcher})` : hook.event,
        detail: hook.origin ?? hook.path,
        keywords: "hook",
        icon: icon("hooks"),
        run: () => go("hooks"),
      })),
      ...(plugins.data?.plugins ?? []).map((plugin) => ({
        id: `plugin:${plugin.id}`,
        group: "Plugins",
        label: plugin.name,
        detail: plugin.description ?? plugin.marketplace,
        keywords: plugin.id,
        icon: icon("plugins"),
        run: () => go("plugins"),
      })),
      ...(projects.data ?? []).map((item) => ({
        id: `project:${item.id}`,
        group: "Projects",
        label: item.name,
        detail: item.exists ? item.path : `Folder not found: ${item.path}`,
        icon: icon("projects"),
        run: () => (item.exists ? void choose(item.id) : go("projects")),
      })),
      ...(profiles.data ?? []).map((profile) => ({
        id: `profile:${profile.id}`,
        group: "Profiles",
        label: profile.name,
        detail: profile.description,
        keywords: "profile",
        icon: icon("profiles"),
        run: () => go("profiles", { id: profile.id }),
      })),
      ...known
        .filter((entry) => entry.kind === "env-var")
        .map((entry) => ({
          id: entry.id,
          group: "Environment variables",
          label: entry.name,
          detail: entry.description,
          icon: SlidersHorizontal,
          code: true,
          // Variables set for Claude Code are kept in the `env` setting.
          run: () => go("settings", { key: "env" }),
        })),
    ];
  });

  const groups = $derived(searchPalette(entries, query));

  // The first result is the chosen one, so that it shows what Enter opens. The list is filtered
  // here and not by the component, which therefore does not move its choice along with the results.
  let chosen = $state("");
  $effect(() => {
    void open;
    chosen = groups[0]?.entries[0]?.id ?? "";
  });
</script>

<!-- Without vimBindings={false} the text box takes Ctrl+K for "up", so the shortcut could not close search, nor open it again while it fades out. -->
<CommandDialog
  bind:open
  bind:value={chosen}
  vimBindings={false}
  title="Search"
  description="Search pages, settings, your skills, servers and projects, and actions"
  class="rounded-2xl!"
  shouldFilter={false}
>
  <CommandInput bind:value={query} placeholder="Search settings, pages and actions" aria-controls="search-results" />
  <CommandList id="search-results" class="max-h-[min(56vh,28rem)]">
    {#if loading.length === 0}
      <CommandEmpty>Nothing matches. Try the setting's key, such as "defaultMode".</CommandEmpty>
    {/if}

    {#each groups as group (group.group)}
      <CommandGroup heading={group.group} value={group.group}>
        {#each group.entries as entry (entry.id)}
          {const [before, match, after] = $derived(markMatch(entry.label, query))}
          <CommandItem value={entry.id} onSelect={entry.run} class="[&>svg:last-child]:hidden">
            {#if entry.icon}<entry.icon />{/if}
            <span class={entry.code ? "font-mono text-xs" : "shrink-0"}>{before}<mark class="text-inherit bg-transparent font-semibold">{match}</mark>{after}</span>
            {#if entry.key}
              {const [start, typed, end] = $derived(markMatch(entry.key, query))}
              <span class="text-fg-subtle min-w-0 truncate font-mono text-xs">{start}<mark class="text-inherit bg-transparent font-semibold">{typed}</mark>{end}</span>
            {:else}
              <span class="text-fg-subtle min-w-0 truncate text-xs">{entry.detail}</span>
            {/if}
            {#if entry.advanced}<span class="text-fg-subtle ml-auto shrink-0 text-xs">Advanced</span>{/if}
            {#if entry.combo}<CommandShortcut class="tracking-normal"><KeyCombo combo={entry.combo} /></CommandShortcut>{/if}
          </CommandItem>
        {/each}
        {#if group.more > 0}
          <p class="text-fg-muted px-3 py-1.5 text-xs">{group.more} more. Type more of the name to find one.</p>
        {/if}
      </CommandGroup>
    {/each}

    {#each failed as source (source.name)}
      <CommandGroup value={`failed ${source.name}`}>
        <CommandItem value={`failed:${source.name}`} onSelect={() => void source.query.refetch()} class="[&>svg:last-child]:hidden">
          <RefreshCw />
          <span>{source.name} could not be read. Try again</span>
        </CommandItem>
      </CommandGroup>
    {/each}
  </CommandList>
  <!-- Outside the list: a list of choices may hold nothing but choices. -->
  {#if loading.length > 0}
    <p class="text-fg-muted shrink-0 px-5 py-2 text-xs" role="status">Still reading: {loading.join(", ")}.</p>
  {/if}
  <div class="bg-sunken text-fg-muted flex shrink-0 flex-wrap gap-x-5 gap-y-1 border-t px-5 py-2.5 text-xs">
    <span class="flex items-center gap-1.5"><Kbd>Enter</Kbd> opens</span>
    <span class="flex items-center gap-1.5"><Kbd>↑</Kbd><Kbd>↓</Kbd> choose</span>
    <span class="flex items-center gap-1.5"><Kbd>Esc</Kbd> closes</span>
  </div>
</CommandDialog>
