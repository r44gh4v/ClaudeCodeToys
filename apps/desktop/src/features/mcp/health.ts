/**
 * Turning a connection check into what each server card shows. The check
 * reports servers by the name Claude Code printed; the page lists them by
 * where they are defined.
 */
import type { McpConnectionReport, McpHealth, McpServer, McpServerHealth, EnvironmentInfo } from "@/lib/ipc";

export type Tone = "success" | "danger" | "warning" | "neutral" | "info";

export const healthLabels: Record<McpHealth, { label: string; tone: Tone }> = {
  connected: { label: "Connected", tone: "success" },
  failed: { label: "Could not connect", tone: "danger" },
  needsAuth: { label: "Needs sign-in", tone: "warning" },
  notChecked: { label: "Not checked", tone: "neutral" },
  unknown: { label: "Unclear result", tone: "neutral" },
};

/** One line under a server's name explaining its result, or null when the label says it all. */
export function explain(health: McpServerHealth): string | null {
  // A sign-in needs no line: the command under the server says what there is to do.
  switch (health.health) {
    case "connected":
    case "needsAuth":
      return null;
    case "failed":
      return health.detail ? `Claude Code said: ${health.detail}` : "Claude Code gave no reason.";
    case "notChecked":
      return health.detail ? `Claude Code did not try it: ${health.detail}` : "Claude Code did not try it.";
    case "unknown":
      return health.detail ? `ClaudeCodeToys did not recognise the answer: ${health.detail}` : "ClaudeCodeToys did not recognise the answer.";
  }
}

/** A server another one replaces is not the one Claude Code checked. */
function isActive(server: McpServer): boolean {
  return server.shadowedBy === null || server.shadowedBy === undefined;
}

/**
 * Whether signing out has something to do: Claude Code stores a sign-in for
 * servers reached over the web, unless they carry their own Authorization
 * header. A name starting with a hyphen would be read as an option.
 */
export function canSignOut(server: McpServer): boolean {
  if (!["http", "sse", "streamable-http"].includes(server.transport)) return false;
  if (!isActive(server) || server.name.startsWith("-")) return false;
  return !server.headerKeys.some((key) => key.toLowerCase() === "authorization");
}

/** The folder a sign-in has to be typed in: a project's server is only known there. */
export function signInFolder(server: McpServer | undefined, projectRoot: string | null): string | null {
  return server?.scope === "project" || server?.scope === "local" ? projectRoot : null;
}

/**
 * The result for a server card: its entry in the check, `"missing"` when
 * the check did not mention a server it should have, or null when there is
 * nothing to show (no check yet, or the server is replaced by another).
 */
export function healthFor(report: McpConnectionReport | null, server: McpServer): McpServerHealth | "missing" | null {
  if (!report || !isActive(server)) return null;
  return report.servers.find((item) => item.name === server.name) ?? "missing";
}

/** Servers in the check that the page does not list, such as those a plugin provides. */
export function unlisted(report: McpConnectionReport, servers: readonly McpServer[]): McpServerHealth[] {
  const names = new Set(servers.map((server) => server.name));
  return report.servers.filter((item) => !names.has(item.name));
}

/** The one thing a server's row says about it. */
export type RowState = McpHealth | "off" | "waiting" | "replaced" | "checking" | "missing";

/**
 * What a listed server's row says, the first that applies; null when there
 * is nothing to say. `checking` is a check that is running now.
 */
export function rowState(report: McpConnectionReport | null, server: McpServer, checking: boolean): RowState | null {
  if (!isActive(server)) return "replaced";
  if (server.approval === "rejected") return "off";
  if (server.approval === "pending") return "waiting";
  if (checking) return "checking";
  const health = healthFor(report, server);
  if (health === null) return null;
  return health === "missing" ? "missing" : health.health;
}

/** The words of the summary, in the order it names them. */
const counted: [RowState, (count: number) => string][] = [
  ["connected", () => "connected"],
  ["failed", () => "could not connect"],
  ["needsAuth", (count) => (count === 1 ? "needs sign-in" : "need sign-in")],
  ["notChecked", () => "not checked"],
  ["unknown", (count) => (count === 1 ? "unclear result" : "unclear results")],
  ["missing", () => "with no result"],
  ["waiting", () => "waiting for approval"],
  ["off", () => "turned off"],
  ["replaced", () => "replaced"],
];

/** "2 connected, 1 could not connect": every server the page lists, by the state its row shows. */
export function summary(report: McpConnectionReport, servers: readonly McpServer[]): string {
  if (report.servers.length === 0) return "Claude Code reported no servers.";
  const states = [...servers.map((server) => rowState(report, server, false)), ...unlisted(report, servers).map((item) => item.health)];
  const parts = counted
    .map(([state, words]) => [states.filter((each) => each === state).length, words] as const)
    .filter(([count]) => count > 0)
    .map(([count, words]) => `${count} ${words(count)}`);
  return `${parts.join(", ")}.`;
}

export interface StartPlan {
  /** Servers the check will start or contact. */
  starting: McpServer[];
  /** Servers Claude Code leaves alone, with why. */
  skipped: { server: McpServer; reason: string }[];
}

/** Which servers a check will start, so the user can be told before it runs. */
export function startPlan(servers: readonly McpServer[]): StartPlan {
  const plan: StartPlan = { starting: [], skipped: [] };
  for (const server of servers) {
    if (!isActive(server)) continue;
    if (server.approval === "pending") plan.skipped.push({ server, reason: "waiting for your approval" });
    else if (server.approval === "rejected") plan.skipped.push({ server, reason: "turned off" });
    else plan.starting.push(server);
  }
  return plan;
}

/** Where programs of an environment run, in words that follow "starts a program". */
export function placeName(env: EnvironmentInfo | undefined): string {
  return env?.wsl ? `in ${env.label}` : "on this computer";
}

/** Where a server runs: a program started in `place`, or an address contacted. */
export function howItStarts(server: McpServer, place: string): string {
  return server.transport === "stdio" ? `starts a program ${place}` : "contacts an address";
}
