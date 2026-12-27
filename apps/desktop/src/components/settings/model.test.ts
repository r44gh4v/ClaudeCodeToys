import { describe, expect, it } from "vitest";
import { credentialSummary } from "./model";

describe("saying where a settings file holds credentials", () => {
  it("names nothing when there is nothing to hide", () => {
    expect(credentialSummary([])).toBe("");
  });

  it("names each setting that holds one, once", () => {
    expect(credentialSummary(["env.GITHUB_TOKEN"])).toBe("A credential is stored under env.GITHUB_TOKEN.");
    expect(credentialSummary(["env.A", "env.B", "env.A"])).toBe("Credentials are stored under env.A and env.B.");
    expect(credentialSummary(["env.A", "env.B", "apiKeyHelper"])).toBe("Credentials are stored under env.A, env.B and apiKeyHelper.");
  });

  it("shortens a long list", () => {
    expect(credentialSummary(["env.A", "env.B", "env.C", "env.D"])).toBe("Credentials are stored under env.A, env.B and 2 more.");
  });
});
