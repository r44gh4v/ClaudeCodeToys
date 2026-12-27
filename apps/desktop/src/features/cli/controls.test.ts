import { describe, expect, it } from "vitest";
import type { ValueSpec } from "@/lib/ipc";
import { controlFor } from "./controls";

const of = (type: string) => ({ valueType: { type } }) as unknown as ValueSpec;

describe("controlFor", () => {
  it.each([
    ["boolean", "flag"],
    ["optional-string", "flag-value"],
    ["unknown", "flag-value"],
    ["list", "list"],
    ["enum", "choice"],
    ["number", "number"],
    ["integer", "number"],
    ["string", "text"],
  ])("gives a %s option the %s control", (type, control) => {
    expect(controlFor(of(type))).toBe(control);
  });

  it("lets an option nothing is known about be given a value or not", () => {
    expect(controlFor(null)).toBe("flag-value");
  });
});
