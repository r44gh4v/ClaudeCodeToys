import { describe, expect, it } from "vitest";
import { columnWords, fileWords, fromWords, levelName, winsWords } from "./levels";

describe("the words for a level", () => {
  it("names the project and never the file's own name", () => {
    expect(fromWords("user", "App")).toBe("From you, in every project");
    expect(fromWords("project", "App")).toBe("From everyone on App");
    expect(fromWords("managed", "App")).toBe("From your organisation");
    expect(fromWords(["user", "project"], "App")).toBe("From you, in every project and everyone on App");
    expect(winsWords("project", "App")).toBe("The project App has its own value, which is used instead");
    expect(winsWords("project", null)).toBe("This project has its own value, which is used instead");
    expect(winsWords("local", "App")).toBe("Your value for the project App is used instead");
    expect(winsWords("user", "App")).toBe("Your own value is used instead");
    expect(winsWords("managed", null)).toBe("Your organisation's value is used instead");
    expect(fileWords("user", null)).toBe("your settings");
    expect(columnWords("local", "App")).toBe("You in App");
    expect(levelName("local", "App")).toBe("You, in App only");
    expect(levelName("project", null)).toBe("Everyone on this project");
  });
});
