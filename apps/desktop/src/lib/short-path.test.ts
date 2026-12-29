import { describe, expect, it } from "vitest";
import { fileName, middle, shortPath } from "./short-path";

describe("shortPath", () => {
  it("writes the home folder as ~ and a project's own files from the project", () => {
    expect(shortPath("/home/me/.claude/settings.json", { home: "/home/me" })).toBe("~/.claude/settings.json");
    expect(shortPath("/work/app/.claude/settings.json", { home: "/home/me", project: "/work/app" })).toBe(".claude/settings.json");
    expect(shortPath("C:\\Homes\\Me\\.claude\\settings.json", { home: "c:\\homes\\me\\" })).toBe("~\\.claude\\settings.json");
  });

  it("leaves a path alone that is only spelt like one inside", () => {
    expect(shortPath("/home/meta/x", { home: "/home/me" })).toBe("/home/meta/x");
    expect(shortPath("/home/Me/x", { home: "/home/me" })).toBe("/home/Me/x");
    expect(shortPath("/home/me", { home: "/home/me" })).toBe("/home/me");
    expect(shortPath("/etc/claude-code/managed-settings.json", { home: null })).toBe("/etc/claude-code/managed-settings.json");
  });
});

describe("middle", () => {
  it("leaves a short path as it is", () => {
    expect(middle("/work/app")).toBe("/work/app");
  });

  it("keeps where a long path starts and what it ends in", () => {
    const short = middle("/home/me/code/clients/2026/the-big-one/services/billing/web-frontend", 40);
    expect(short).toBe("/home/me/…/services/billing/web-frontend");
    expect(middle("C:\\Homes\\me\\Documents\\clients\\2026\\the-big-one\\billing", 32)).toBe("C:\\Homes\\…\\the-big-one\\billing");
  });

  it("cuts through a single name that is too long by itself", () => {
    const short = middle(`/work/${"a".repeat(80)}`, 30);
    expect(short).toHaveLength(29);
    expect(short).toContain("…");
  });
});

describe("fileName", () => {
  it("is the last part, on either kind of system", () => {
    expect(fileName("/home/me/.claude/settings.json")).toBe("settings.json");
    expect(fileName("C:\\work\\app\\")).toBe("app");
  });
});
