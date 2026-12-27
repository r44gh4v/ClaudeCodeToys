import { describe, expect, it } from "vitest";
import type { UsageSummary } from "@/lib/ipc";
import { usageCsv } from "./export";

const tokens = { input: 1, output: 2, cacheRead: 3, cacheWrite: 4 };

describe("usageCsv", () => {
  it("lists days, models and projects", () => {
    const csv = usageCsv({
      days: [{ date: "2026-11-10", tokens, messages: 5, sessions: 1 }],
      models: [{ model: "model-a", tokens, messages: 5 }],
      projects: [{ path: '/work/a, "b"', tokens, messages: 5, sessions: 1 }],
    } as unknown as UsageSummary);
    expect(csv.split("\r\n").slice(1, 4)).toEqual(["Day,2026-11-10,1,2,3,4,5,1", "Model,model-a,1,2,3,4,5,", 'Project,"/work/a, ""b""",1,2,3,4,5,1']);
  });

  it("does not let a folder name run as a formula", () => {
    const csv = usageCsv({ days: [], models: [], projects: [{ path: "=cmd()", tokens, messages: 1, sessions: 1 }] } as unknown as UsageSummary);
    expect(csv).toContain("Project,'=cmd(),");
  });
});
