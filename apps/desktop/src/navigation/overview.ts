/**
 * The sections of the Overview page, in their default order. The Overview
 * shows them in the order, and with the visibility, chosen on the
 * Preferences page (preference `dashboard`). Both pages read this list, so
 * a new section is one entry here plus its block on the Overview.
 */

export interface OverviewSection {
  id: string;
  title: string;
  /** One line in the Preferences list. */
  description: string;
}

export const overviewSections: readonly OverviewSection[] = [
  { id: "status", title: "Claude Code status", description: "The installed version, and the project you are working on" },
  { id: "attention", title: "Needs a look", description: "Problems worth fixing. Shown only when there are some" },
  { id: "settings", title: "Where your settings come from", description: "The settings files Claude Code combines" },
  { id: "extensions", title: "What Claude Code has to work with", description: "MCP servers, skills, agents and the profile applied last" },
  { id: "history", title: "Recent changes", description: "The last changes made here, which can be undone" },
  { id: "registry", title: "What ClaudeCodeToys knows about your version", description: "How many options, settings and variables were found" },
];
