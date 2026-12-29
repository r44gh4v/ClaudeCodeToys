import { describe, expect, it } from "vitest";
import { projectName } from "./project-name";

describe("a registered project's name", () => {
  const projects = [
    { path: "/work/app", name: "App" },
    { path: "C:\\work\\Website", name: "Website" },
  ];

  it("is found by the folder, with or without a closing slash", () => {
    expect(projectName("/work/app", projects)).toBe("App");
    expect(projectName("/work/app/", projects)).toBe("App");
  });

  it("is found on Windows with either slash and any case", () => {
    expect(projectName("c:/work/website", projects)).toBe("Website");
  });

  it("is not given to another folder, nor by case on Linux", () => {
    expect(projectName("/work/App", projects)).toBeUndefined();
    expect(projectName("/work/app/api", projects)).toBeUndefined();
    expect(projectName("/work/app", undefined)).toBeUndefined();
  });
});
