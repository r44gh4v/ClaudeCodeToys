/**
 * The page registry: every destination in the app, in sidebar order.
 * The sidebar, the command palette and the router all read this list, so
 * adding a page is one entry here plus its component.
 */
import Blocks from "@lucide/svelte/icons/blocks";
import Bot from "@lucide/svelte/icons/bot";
import FolderGit2 from "@lucide/svelte/icons/folder-git-2";
import Gauge from "@lucide/svelte/icons/gauge";
import History from "@lucide/svelte/icons/history";
import Layers from "@lucide/svelte/icons/layers";
import LayoutDashboard from "@lucide/svelte/icons/layout-dashboard";
import MessagesSquare from "@lucide/svelte/icons/messages-square";
import MonitorCog from "@lucide/svelte/icons/monitor-cog";
import NotebookText from "@lucide/svelte/icons/notebook-text";
import Palette from "@lucide/svelte/icons/palette";
import PanelBottom from "@lucide/svelte/icons/panel-bottom";
import Plug from "@lucide/svelte/icons/plug";
import Settings from "@lucide/svelte/icons/settings";
import ShieldCheck from "@lucide/svelte/icons/shield-check";
import SlidersHorizontal from "@lucide/svelte/icons/sliders-horizontal";
import Sparkles from "@lucide/svelte/icons/sparkles";
import Stethoscope from "@lucide/svelte/icons/stethoscope";
import SquareTerminal from "@lucide/svelte/icons/square-terminal";
import Webhook from "@lucide/svelte/icons/webhook";
import type { Component } from "svelte";

export type PageGroup = "overview" | "configure" | "extend" | "workspace" | "insight" | "app";

export interface PageDefinition {
  /** Route path: `settings` is reached at `#/settings`. Empty is the home page. */
  path: string;
  title: string;
  /** One line shown in the command palette. */
  summary: string;
  group: PageGroup;
  icon: Component<{ class?: string }>;
  /** Extra words the command palette matches. */
  keywords?: string;
  load: () => Promise<{ default: Component }>;
}

/** A page as declared below: `file` is its component under src/features. */
type PageDeclaration = Omit<PageDefinition, "load"> & { file: string };

export const groupTitles: Record<PageGroup, string | null> = {
  overview: null,
  configure: "Configure",
  extend: "Extend",
  workspace: "Workspace",
  insight: "Insight",
  app: null,
};

const declarations: readonly PageDeclaration[] = [
  {
    path: "",
    title: "Overview",
    summary: "Installation, configuration health and recent changes",
    group: "overview",
    icon: LayoutDashboard,
    keywords: "dashboard home status",
    file: "dashboard/DashboardPage.svelte",
  },
  {
    path: "settings",
    title: "Settings",
    summary: "Every Claude Code setting, with where each value comes from",
    group: "configure",
    icon: SlidersHorizontal,
    keywords: "config configuration settings.json model preferences",
    file: "settings/SettingsPage.svelte",
  },
  {
    path: "launch",
    title: "Launch options",
    summary: "Command-line flags and a command builder",
    group: "configure",
    icon: SquareTerminal,
    keywords: "cli flags options arguments command line",
    file: "cli/CliPage.svelte",
  },
  {
    path: "permissions",
    title: "Permissions",
    summary: "What Claude may do without asking, and what is blocked",
    group: "configure",
    icon: ShieldCheck,
    keywords: "allow deny ask rules sandbox security",
    file: "permissions/PermissionsPage.svelte",
  },
  {
    path: "instructions",
    title: "Instructions",
    summary: "CLAUDE.md files, rules and memory",
    group: "configure",
    icon: NotebookText,
    keywords: "memory claude.md rules instructions",
    file: "documents/InstructionsPage.svelte",
  },
  {
    path: "statusline",
    title: "Status line",
    summary: "A line of your own under Claude Code's prompt",
    group: "configure",
    icon: PanelBottom,
    keywords: "statusline status bar footer prompt command script",
    file: "statusline/StatusLinePage.svelte",
  },
  {
    path: "skills",
    title: "Skills and commands",
    summary: "Skills, slash commands and output styles",
    group: "extend",
    icon: Sparkles,
    keywords: "skill slash command output style",
    file: "documents/SkillsPage.svelte",
  },
  {
    path: "agents",
    title: "Agents",
    summary: "Subagents and their tools and models",
    group: "extend",
    icon: Bot,
    keywords: "subagent agents",
    file: "documents/AgentsPage.svelte",
  },
  {
    path: "hooks",
    title: "Hooks",
    summary: "Commands that run automatically at points in a session",
    group: "extend",
    icon: Webhook,
    keywords: "hook events automation",
    file: "hooks/HooksPage.svelte",
  },
  {
    path: "mcp",
    title: "MCP servers",
    summary: "Servers that give Claude extra tools",
    group: "extend",
    icon: Plug,
    keywords: "model context protocol server tools",
    file: "mcp/McpPage.svelte",
  },
  {
    path: "plugins",
    title: "Plugins",
    summary: "Installed plugins and marketplaces",
    group: "extend",
    icon: Blocks,
    keywords: "plugin marketplace install",
    file: "plugins/PluginsPage.svelte",
  },
  {
    path: "projects",
    title: "Projects",
    summary: "Folders you use Claude Code in",
    group: "workspace",
    icon: FolderGit2,
    keywords: "workspace folder repository",
    file: "projects/ProjectsPage.svelte",
  },
  {
    path: "profiles",
    title: "Profiles",
    summary: "Named sets of settings you can apply in one step",
    group: "workspace",
    icon: Layers,
    keywords: "preset template profile apply",
    file: "profiles/ProfilesPage.svelte",
  },
  {
    path: "environments",
    title: "Environments",
    summary: "This computer, WSL distributions and their installations",
    group: "workspace",
    icon: MonitorCog,
    keywords: "wsl windows linux macos install version path",
    file: "environments/EnvironmentsPage.svelte",
  },
  {
    path: "history",
    title: "History",
    summary: "Changes made to configuration files, with one-click restore",
    group: "workspace",
    icon: History,
    keywords: "undo backup restore rollback changes",
    file: "history/HistoryPage.svelte",
  },
  {
    path: "usage",
    title: "Usage",
    summary: "Tokens, sessions and estimated cost from local transcripts",
    group: "insight",
    icon: Gauge,
    keywords: "analytics tokens cost statistics",
    file: "usage/UsagePage.svelte",
  },
  {
    path: "conversations",
    title: "Conversations",
    summary: "Recent conversations and the command that continues each",
    group: "insight",
    icon: MessagesSquare,
    keywords: "resume session history recent chat",
    file: "conversations/ConversationsPage.svelte",
  },
  {
    path: "diagnostics",
    title: "Diagnostics",
    summary: "Checks for common problems, with suggested fixes",
    group: "insight",
    icon: Stethoscope,
    keywords: "doctor health check troubleshoot problems",
    file: "diagnostics/DiagnosticsPage.svelte",
  },
  {
    path: "appearance",
    title: "Appearance",
    summary: "Theme, light or dark, density and motion",
    group: "app",
    icon: Palette,
    keywords: "theme dark light density motion about",
    file: "appearance/AppearancePage.svelte",
  },
  {
    path: "preferences",
    title: "Preferences",
    summary: "Keyboard shortcuts, and what the sidebar and Overview show",
    group: "app",
    icon: Settings,
    keywords: "keyboard shortcuts keys hotkeys sidebar overview dashboard layout order arrange hide show customise customize export import",
    file: "preferences/PreferencesPage.svelte",
  },
];

// Only pages whose component exists are offered, so the sidebar never
// links to something that is not built.
const modules = import.meta.glob<{ default: Component }>("../features/**/*Page.svelte");

export const pages: readonly PageDefinition[] = declarations.flatMap((declaration) => {
  const load = modules[`../features/${declaration.file}`];
  return load ? [{ ...declaration, load }] : [];
});

export function findPage(path: string): PageDefinition | undefined {
  return pages.find((page) => page.path === path);
}

/**
 * A page's id in saved layouts and in shortcut names: its path, and
 * `overview` for the home page, whose path is empty.
 */
export function pageId(page: Pick<PageDefinition, "path">): string {
  return page.path || "overview";
}

/** Pages that always stay in the sidebar, so the place to change it is never lost. */
export const alwaysInSidebar: ReadonlySet<string> = new Set(["preferences"]);
