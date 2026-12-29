/**
 * Where a plugin is installed or switched on, and the commands that act on
 * it. A project or local level belongs to a folder, so its command has to
 * run there.
 */
import type { CatalogPlugin, ConfigScope, PluginInfo, PluginInstall } from "@/lib/ipc";
import { scopeOrder } from "@/design-system";

export type Level = Exclude<ConfigScope, "managed">;

export const levelLabels: Record<ConfigScope, string> = {
  user: "you, in every project",
  project: "everyone on this project",
  local: "you, in this project only",
  managed: "your organisation",
};

export interface PluginCommand {
  args: string[];
  cwd: string | null;
}

export function pluginCommand(action: "install" | "update" | "uninstall", id: string, scope: Level, folder: string | null | undefined): PluginCommand {
  return { args: ["plugin", action, id, "-s", scope], cwd: scope === "user" ? null : (folder ?? null) };
}

/** Why the app cannot update or remove this install, or null when it can. */
export function lockedReason(install: PluginInstall): string | null {
  if (install.scope === "managed") return "Your organisation installed this, so it cannot be changed here.";
  if (install.scope !== "user" && !install.projectRoot) {
    return install.projectPath
      ? `Add ${install.projectPath} on the Projects page to update or remove this copy.`
      : "Claude Code did not record which project this copy belongs to, so it cannot be changed here.";
  }
  return null;
}

/** Who a copy is for, with its folder when it belongs to one. */
export function copyTarget(install: PluginInstall): string {
  const folder = install.scope === "user" || install.scope === "managed" ? null : (install.projectRoot ?? install.projectPath);
  return folder ? `${levelLabels[install.scope]} (${folder})` : levelLabels[install.scope];
}

export function installLabel(install: PluginInstall): string {
  return `Installed for ${copyTarget(install)}`;
}

/** The highest settings level above `level` that also turns the plugin on or off. */
export function decidedAbove(plugin: PluginInfo, level: Level) {
  const above = plugin.enablement.filter((entry) => scopeOrder.indexOf(entry.scope) > scopeOrder.indexOf(level));
  return above.sort((a, b) => scopeOrder.indexOf(a.scope) - scopeOrder.indexOf(b.scope)).at(-1);
}

export function isInstalledAt(installed: readonly PluginInfo[], id: string, level: Level): boolean {
  return installed.some((plugin) => plugin.id === id && plugin.installs.some((install) => install.scope === level && install.applies));
}

/** What a catalogue entry says the plugin brings, one kind to a line. */
function contentsParts(entry: CatalogPlugin): string[] {
  const parts = (
    [
      ["Skills", entry.skills],
      ["Agents", entry.agents],
      ["Commands", entry.commands],
    ] as const
  )
    .filter(([, names]) => names.length > 0)
    .map(([label, names]) => `${label}: ${names.join(", ")}`);
  if (entry.hasHooks) parts.push("Hooks");
  if (entry.hasMcpServers) parts.push("MCP servers");
  return parts;
}

export function contentsSummary(entry: CatalogPlugin): string {
  return contentsParts(entry).join(" · ");
}

/** What is said before a plugin is installed, from what is already on this computer. */
export interface InstallQuestion {
  id: string;
  name: string;
  /** Null when the name given names none: Claude Code then finds it. */
  marketplace: string | null;
  brings: string[];
  needs: string[];
  /** False when some of what it contains is only known once it is downloaded. */
  complete: boolean;
}

export function installQuestion(id: string, catalog: readonly CatalogPlugin[]): InstallQuestion {
  const entry = catalog.find((item) => item.id === id);
  const at = id.lastIndexOf("@");
  return {
    id,
    name: at > 0 ? id.slice(0, at) : id,
    marketplace: entry?.marketplace ?? (at > 0 ? id.slice(at + 1) : null),
    brings: entry ? contentsParts(entry) : [],
    needs: entry?.dependencies ?? [],
    complete: entry?.downloaded === true,
  };
}

/** Catalogue entries matching every word typed. */
export function searchCatalog(entries: readonly CatalogPlugin[], query: string): CatalogPlugin[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return entries.filter((entry) => {
    const text = [entry.name, entry.marketplace, entry.description, entry.category, entry.author, ...entry.skills, ...entry.agents, ...entry.commands]
      .filter(Boolean)
      .join(" ")
      .toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
