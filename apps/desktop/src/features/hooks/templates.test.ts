import { describe, expect, it } from "vitest";
import { type Platform, hooksFor, platformOf, templatesFor } from "./templates";

const PLATFORMS: Platform[] = ["windows", "macos", "linux", "wsl"];

describe("ready-made hooks", () => {
  it("picks the system the environment runs", () => {
    expect(platformOf({ kind: "wsl", os: "linux" })).toBe("wsl");
    expect(platformOf({ kind: "host", os: "macos" })).toBe("macos");
  });

  it.each([
    ["windows", "powershell.exe"],
    ["wsl", "powershell.exe"],
    ["macos", "osascript"],
    ["linux", "notify-send"],
  ] as const)("tells %s users with its own program", (platform, program) => {
    const [notify] = templatesFor(platform);
    expect(notify!.command.startsWith(program)).toBe(true);
  });

  it.each(PLATFORMS)("gives %s commands that every shell passes on unchanged", (platform) => {
    for (const template of templatesFor(platform)) {
      // Outside single quotes there is nothing for a shell to expand.
      expect(template.command.replaceAll(/'[^']*'/g, "")).not.toMatch(/[$`"\\]/);
    }
  });

  it("downloads nothing to format a file", () => {
    for (const platform of PLATFORMS) expect(templatesFor(platform)[1]!.command).not.toMatch(/npx|install /);
  });

  it("looks for Prettier where versions 2 and 3 keep it", () => {
    const command = templatesFor("linux")[1]!.command;
    expect(command).toContain("bin/prettier.cjs");
    expect(command).toContain("bin-prettier.js");
  });

  it("shapes a template like the hooks setting", () => {
    const [notify, format] = templatesFor("linux");
    expect(hooksFor(notify!)).toEqual({ Notification: [{ hooks: [{ type: "command", command: notify!.command, timeout: 15 }] }] });
    expect(hooksFor(format!)).toMatchObject({ PostToolUse: [{ matcher: "Edit|Write" }] });
  });
});
