import { describe, expect, it } from "vitest";
import type { McpConnectionReport, McpServer, McpServerHealth } from "@/lib/ipc";
import { explain, healthFor, rowState, startPlan, summary, unlisted } from "./health";

function server(name: string, over: Partial<McpServer> = {}): McpServer {
  return {
    name,
    scope: "user",
    owner: "user",
    transport: "stdio",
    command: "npx",
    args: [name],
    envKeys: [],
    headerKeys: [],
    config: {},
    source: "/home/me/.claude.json",
    approval: "not-needed",
    rejectedIn: [],
    problems: [],
    ...over,
  };
}

const result = (name: string, health: McpServerHealth["health"], detail: string | null = null): McpServerHealth => ({ name, health, endpoint: `npx ${name}`, detail });

function report(servers: McpServerHealth[]): McpConnectionReport {
  return { environment: "host", checkedAt: "2026-12-05T10:00:00Z", commandLine: "claude mcp list", servers, output: [], exitCode: 0, timedOut: false };
}

describe("a check's result on each server card", () => {
  const check = report([result("notes", "connected"), result("wiki", "needsAuth"), result("plugin:tools:lint", "connected")]);

  it("matches by name, and only the server Claude Code uses", () => {
    expect(healthFor(check, server("notes"))).toMatchObject({ health: "connected" });
    expect(healthFor(check, server("notes", { scope: "project", shadowedBy: "local" }))).toBeNull();
    expect(healthFor(check, server("calendar"))).toBe("missing");
    expect(healthFor(null, server("notes"))).toBeNull();
  });

  it("lists what the check found that the page does not show", () => {
    expect(unlisted(check, [server("notes"), server("wiki")]).map((item) => item.name)).toEqual(["plugin:tools:lint"]);
  });

  it("sums up every server the page lists, by the state its row shows", () => {
    const listed = [
      server("notes"),
      server("wiki"),
      server("calendar"),
      server("shared", { scope: "project", approval: "pending" }),
      server("off", { scope: "project", approval: "rejected" }),
      server("notes", { scope: "project", shadowedBy: "user", approval: "approved" }),
    ];
    expect(summary(check, listed)).toBe("2 connected, 1 needs sign-in, 1 with no result, 1 waiting for approval, 1 turned off, 1 replaced.");
    expect(summary(report([]), listed)).toBe("Claude Code reported no servers.");
    expect(summary(report([result("a", "failed"), result("b", "unknown")]), [])).toBe("1 could not connect, 1 unclear result.");
    expect(summary(report([result("a", "needsAuth"), result("b", "needsAuth")]), [])).toBe("2 need sign-in.");
  });

  it("gives each row one state, the first that applies", () => {
    expect(rowState(check, server("notes"), false)).toBe("connected");
    expect(rowState(check, server("notes"), true)).toBe("checking");
    expect(rowState(check, server("shared", { scope: "project", approval: "pending" }), true)).toBe("waiting");
    expect(rowState(check, server("off", { scope: "project", approval: "rejected" }), false)).toBe("off");
    expect(rowState(check, server("calendar"), false)).toBe("missing");
    expect(rowState(null, server("notes", { approval: "approved" }), false)).toBeNull();
  });

  it("explains each result in a sentence", () => {
    expect(explain(result("a", "connected"))).toBeNull();
    expect(explain(result("a", "failed", "refused"))).toBe("Claude Code said: refused");
    expect(explain(result("a", "failed"))).toBe("Claude Code gave no reason.");
    expect(explain(result("wiki", "needsAuth"))).toBeNull();
    expect(explain(result("a", "notChecked", "Pending approval"))).toContain("Pending approval");
    expect(explain(result("a", "unknown", "??"))).toContain("did not recognise");
  });
});

describe("what a check will start", () => {
  it("names the servers it starts and those Claude Code leaves alone", () => {
    const plan = startPlan([
      server("notes"),
      server("web", { transport: "http", url: "https://example.com/mcp" }),
      server("shared", { scope: "project", approval: "pending" }),
      server("off", { scope: "project", approval: "rejected" }),
      server("notes", { scope: "project", shadowedBy: "user", approval: "approved" }),
    ]);
    expect(plan.starting.map((item) => item.name)).toEqual(["notes", "web"]);
    expect(plan.skipped.map((item) => [item.server.name, item.reason])).toEqual([
      ["shared", "waiting for your approval"],
      ["off", "turned off"],
    ]);
  });
});
