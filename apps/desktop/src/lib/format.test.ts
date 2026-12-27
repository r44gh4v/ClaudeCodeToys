import { describe, expect, it } from "vitest";
import { compact, count, dateTime, relativeTime, titleFromKey, withArticle } from "./format";

describe("titleFromKey", () => {
  it("turns the last part of a settings key into a readable title", () => {
    expect(titleFromKey("permissions.defaultMode")).toBe("Default mode");
    expect(titleFromKey("cleanupPeriodDays")).toBe("Cleanup period days");
    expect(titleFromKey("model")).toBe("Model");
    expect(titleFromKey("include_co_authored_by")).toBe("Include co authored by");
    expect(titleFromKey("some-future-setting")).toBe("Some future setting");
  });

  it("leaves acronyms as they are", () => {
    expect(titleFromKey("enableAllProjectMCPServers")).toBe("Enable all project MCP servers");
    expect(titleFromKey("disableAllHooks")).toBe("Disable all hooks");
    expect(titleFromKey("awsAuthRefresh")).toBe("Aws auth refresh");
    expect(titleFromKey("env.API_URL")).toBe("API URL");
  });

  it("falls back to the key when nothing readable is left", () => {
    expect(titleFromKey("")).toBe("");
    expect(titleFromKey("a.")).toBe("a.");
    expect(titleFromKey("__")).toBe("__");
  });
});

describe("relativeTime", () => {
  const now = new Date("2026-11-17T12:00:00Z");

  it("says just now for anything under a minute, either side", () => {
    expect(relativeTime("2026-11-17T11:59:30Z", now)).toBe("just now");
    expect(relativeTime("2026-11-17T12:00:20Z", now)).toBe("just now");
  });

  it("picks the largest unit that fits", () => {
    // The wording is the locale's; the number and the unit are what matter.
    expect(relativeTime("2026-11-17T11:55:00Z", now)).toMatch(/5/);
    expect(relativeTime("2026-11-17T09:00:00Z", now)).toMatch(/3/);
    expect(relativeTime("2026-11-10T12:00:00Z", now)).not.toMatch(/7/); // a week, not seven days
    expect(relativeTime("2026-11-17T11:55:00Z", now)).not.toBe(relativeTime("2026-11-17T09:00:00Z", now));
  });

  it("returns the input unchanged when it is not a date", () => {
    expect(relativeTime("not a date", now)).toBe("not a date");
    expect(relativeTime("", now)).toBe("");
  });
});

describe("dateTime", () => {
  it("formats a valid timestamp and passes a bad one through", () => {
    expect(dateTime("2026-11-17T14:05:00Z")).toMatch(/2026/);
    expect(dateTime("nonsense")).toBe("nonsense");
  });
});

describe("count and compact", () => {
  it("keeps small numbers whole and shortens large ones, however the reader's region writes them", () => {
    expect(count(7)).toBe("7");
    expect(count(1234).replace(/\D/g, "")).toBe("1234");
    expect(compact(950)).toBe("950");
    // "1.2M" in some regions, "12L" in others: shorter than the full figure, and starting with a digit.
    const short = compact(1_200_000);
    expect(short).toMatch(/^\d/);
    expect(short.length).toBeLessThan(count(1_200_000).length);
    expect(short).not.toBe(compact(950));
  });
});

describe("withArticle", () => {
  it("picks a or an from the first letter of the noun", () => {
    expect(withArticle("skill")).toBe("a skill");
    expect(withArticle("agent")).toBe("an agent");
    expect(withArticle("output style")).toBe("an output style");
    expect(withArticle("instruction file")).toBe("an instruction file");
  });
});
