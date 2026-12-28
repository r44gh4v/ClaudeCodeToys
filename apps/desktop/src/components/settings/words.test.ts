import { describe, expect, it } from "vitest";
import { columnWords, fileWords, fromWords, levelWords, winsWords } from "./words";

describe("the words for a level", () => {
  it("names the project and never the file's own name", () => {
    expect(fromWords("user", "App")).toBe("From your settings");
    expect(fromWords("project", "App")).toBe("From App");
    expect(fromWords("managed", "App")).toBe("From your organisation");
    expect(winsWords("project", "App")).toBe("The value of App wins");
    expect(winsWords("managed", null)).toBe("The value of your organisation wins");
    expect(fileWords("user", null)).toBe("your settings");
    expect(columnWords("local", "App")).toBe("You in App");
    expect(levelWords("local", "App")).toBe("You, in App only");
    expect(levelWords("project", null)).toBe("Everyone on this project");
  });
});
