/** Launch commands the user saved, kept as one app preference. */
import type { JsonValue, ShellKind } from "@/lib/ipc";
import type { Typed } from "./positionals";

export const SETUPS_KEY = "launch.setups";

export interface Setup {
  name: string;
  /** The command's own words, joined by spaces; "" is `claude` itself. */
  command: string;
  options: Record<string, JsonValue>;
  arguments: Typed;
  shell?: ShellKind;
}

/** Reads the stored value, leaving out anything this version cannot use. */
export function readSetups(value: unknown): Setup[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item: unknown) => {
    const setup = item as Partial<Setup> | null;
    if (typeof setup?.name !== "string" || typeof setup.command !== "string") return [];
    return [{ ...setup, name: setup.name, command: setup.command, options: setup.options ?? {}, arguments: setup.arguments ?? {} }];
  });
}

/** Adds a setup, replacing one of the same name. */
export function withSetup(setups: Setup[], setup: Setup): Setup[] {
  return [...setups.filter((item) => item.name !== setup.name), setup].sort((a, b) => a.name.localeCompare(b.name));
}
