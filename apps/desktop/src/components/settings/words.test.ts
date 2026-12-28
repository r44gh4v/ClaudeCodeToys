import { describe, expect, it } from "vitest";
import { columnWords, fileWords, fromWords, levelWords, reasonWords, winsWords } from "./words";

describe("the words for a level", () => {
  it("names the project and never the file's own name", () => {
    expect(fromWords("user", "App")).toBe("From your settings");
    expect(fromWords("project", "App")).toBe("From App");
    expect(fromWords("managed", "App")).toBe("From your organisation");
    expect(winsWords("project", "App")).toBe("App's own value is used instead");
    expect(winsWords("project", null)).toBe("This project's own value is used instead");
    expect(winsWords("local", "App")).toBe("Your value for App is used instead");
    expect(winsWords("user", "App")).toBe("Your own value is used instead");
    expect(winsWords("managed", null)).toBe("Your organisation's value is used instead");
    expect(fileWords("user", null)).toBe("your settings");
    expect(columnWords("local", "App")).toBe("You in App");
    expect(levelWords("local", "App")).toBe("You, in App only");
    expect(levelWords("project", null)).toBe("Everyone on this project");
  });

  it("says a quoted choice as the lists do", () => {
    expect(reasonWords('"bypassPermissions" only takes effect there.')).toBe('"Bypass permissions" only takes effect there.');
    expect(reasonWords("This key belongs elsewhere.")).toBe("This key belongs elsewhere.");
  });
});
