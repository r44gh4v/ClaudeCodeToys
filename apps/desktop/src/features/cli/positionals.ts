/** The values a command takes by position: what was typed, and what is still missing. */
import { titleFromKey } from "@/lib/format";
import type { Positional } from "@/lib/ipc";

export type Typed = Record<string, string | string[]>;

export interface Filled {
  /** In the order the command takes them. */
  values: string[];
  /** Required ones with nothing typed. */
  missing: string[];
  /** Left empty although a later one is filled, so the later one would take its place. */
  gaps: string[];
}

/** Plain words for the code words a help screen uses. Any other is spelled out from its name. */
const words: Record<string, string> = {
  args: "Extra arguments",
  commandOrUrl: "Command or web address",
  url: "Web address",
};

export const positionalWords = (name: string): string => words[name] ?? titleFromKey(name);

export function fill(positionals: Positional[], typed: Typed): Filled {
  const values: string[] = [];
  const missing: string[] = [];
  const gaps: string[] = [];
  const empty: string[] = [];
  for (const positional of positionals) {
    const value = typed[positional.name];
    const given = (Array.isArray(value) ? value : [value ?? ""]).map((item) => item.trim()).filter((item) => item !== "");
    if (given.length === 0) {
      if (positional.required) missing.push(positional.name);
      empty.push(positional.name);
      continue;
    }
    gaps.push(...empty.splice(0));
    values.push(...given);
  }
  return { values, missing, gaps };
}
