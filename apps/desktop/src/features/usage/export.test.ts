import { describe, expect, it } from "vitest";
import type { UsageSummary } from "@/lib/ipc";
import { COST_COVERS, usageCsv } from "./export";

const tokens = { input: 1, output: 2, cacheRead: 3, cacheWrite: 4 };

describe("usageCsv", () => {
  it("lists days, models and projects", () => {
    const csv = usageCsv({
      days: [{ date: "2026-11-10", tokens, messages: 5, sessions: 1 }],
      models: [{ model: "model-a", tokens, messages: 5 }],
      projects: [{ path: '/work/a, "b"', tokens, messages: 5, sessions: 1 }],
    } as unknown as UsageSummary);
    expect(csv.split("\r\n").slice(1, 4)).toEqual(["Day,2026-11-10,1,2,3,4,5,1,", "Model,model-a,1,2,3,4,5,,", 'Project,"/work/a, ""b""",1,2,3,4,5,1,']);
  });

  it("carries Claude Code's cost estimates and says what they cover", () => {
    const csv = usageCsv({
      from: "2026-11-04",
      to: "2026-11-10",
      totals: tokens,
      messages: 5,
      sessions: 2,
      recordedCostUsd: 1.5,
      days: [],
      models: [],
      projects: [{ path: "/work/a", tokens, messages: 5, sessions: 2, recordedCostUsd: 1.5 }],
    } as unknown as UsageSummary);
    expect(csv.split("\r\n")).toEqual([
      "Group,Name,Input,Output,Read from cache,Written to cache,Responses,Sessions,Cost estimate (USD)",
      "Project,/work/a,1,2,3,4,5,2,1.5",
      "Total,2026-11-04 to 2026-11-10,1,2,3,4,5,2,1.5",
      `Note,"${COST_COVERS}"`,
      "",
    ]);
  });

  it("says nothing about cost when none was recorded", () => {
    const csv = usageCsv({ days: [], models: [], projects: [], recordedCostUsd: null } as unknown as UsageSummary);
    expect(csv).not.toContain("Note,");
    expect(csv).not.toContain("Total,");
  });

  it("does not let a folder name run as a formula", () => {
    const csv = usageCsv({ days: [], models: [], projects: [{ path: "=cmd()", tokens, messages: 1, sessions: 1 }] } as unknown as UsageSummary);
    expect(csv).toContain("Project,'=cmd(),");
  });
});
