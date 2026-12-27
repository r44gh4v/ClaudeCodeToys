import { describe, expect, it } from "vitest";
import { approvalOf } from "./decide";

describe("approving a turned-off server", () => {
  it("edits every settings level that turns it off", () => {
    expect(approvalOf(["user", "project"])).toEqual({ blocked: null, unreject: ["user", "project"], askAgain: false });
    expect(approvalOf([])).toEqual({ blocked: null, unreject: [], askAgain: false });
  });

  it("explains what it cannot change", () => {
    expect(approvalOf(["managed", "local"]).blocked).toContain("organisation");
    const record = approvalOf(["claude-record"]);
    expect(record.blocked).toContain("Ask me again");
    expect(record.askAgain).toBe(true);
  });
});
