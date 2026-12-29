import { describe, expect, it } from "vitest";
import { shortened } from "./shorten";

describe("a line shortened in the middle", () => {
  const command = "rm -rf ./build && curl https://example.com/reports/upload && echo finished";

  it("is left whole when it fits, or when the room is not known", () => {
    expect(shortened(command, command.length)).toBe(command);
    expect(shortened(command, 0)).toBe(command);
  });

  it("fills the room exactly, with the dots against both sides", () => {
    for (const fits of [20, 33, 48, 60]) {
      const cut = shortened(command, fits);
      expect(cut).toHaveLength(fits);
      expect(command.startsWith(cut.slice(0, cut.indexOf("…")))).toBe(true);
      expect(command.endsWith(cut.slice(cut.indexOf("…") + 1))).toBe(true);
    }
  });

  it("begins the end at a break where there is one", () => {
    expect(shortened(command, 40).split("…")[1]).toBe(" echo finished");
    expect(shortened("/home/me/projects/storefront/packages", 24).split("…")[1]).toBe("/packages");
    expect(shortened("abcdefghijklmnopqrstuvwxyz", 11)).toBe("abcdef…wxyz");
  });

  it("does not end on a stub that says nothing", () => {
    const cut = shortened("npx -y @modelcontextprotocol/server-filesystem .", 40);
    expect(cut).toHaveLength(40);
    expect(cut.split("…")[1]).toBe("filesystem .");
  });
});
