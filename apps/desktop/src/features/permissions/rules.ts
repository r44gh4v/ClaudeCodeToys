import type { FileRef, JsonEdit, JsonValue, RuleList } from "@/lib/ipc";

/** The three rule lists, in the order Claude Code reads them. */
export const lists: { list: RuleList; title: string; choice: string; description: string; empty: string }[] = [
  { list: "deny", title: "Blocked", choice: "Block", description: "Claude cannot do these, even if another rule allows them. Blocks win over everything else.", empty: "Nothing is blocked at this level." },
  { list: "ask", title: "Always ask", choice: "Ask", description: "Claude stops and asks every time, even if another rule would allow it.", empty: "No always-ask rules at this level." },
  { list: "allow", title: "Allowed without asking", choice: "Allow", description: "Claude does these without stopping to ask.", empty: "Nothing is pre-approved at this level." },
];

/** The rules of one list, each with its place in the file. */
export function rulesIn(value: JsonValue | undefined, list: RuleList): { rule: string; index: number }[] {
  const permissions = typeof value === "object" && value !== null && !Array.isArray(value) ? value.permissions : undefined;
  const rules = typeof permissions === "object" && permissions !== null && !Array.isArray(permissions) ? permissions[list] : undefined;
  return Array.isArray(rules) ? rules.flatMap((rule, index) => (typeof rule === "string" ? [{ rule, index }] : [])) : [];
}

/** One rule of one file, as it stood when it was chosen. */
export interface RuleTarget {
  file: FileRef;
  revision: string | null;
  list: RuleList;
  /** Its place in the list in the file. */
  index: number;
  rule: string;
  /** It holds a credential, so messages about the change do not name it. */
  secret: boolean;
  /** It holds a credential and has not been asked to be shown. */
  masked: boolean;
  /** Every list of the file, by place; an entry that is no text is null. */
  rules: Record<RuleList, (string | null)[]>;
}

export function rulesByPlace(value: JsonValue | undefined): RuleTarget["rules"] {
  const placed = (list: RuleList) => {
    const found: (string | null)[] = [];
    for (const { rule, index } of rulesIn(value, list)) {
      while (found.length < index) found.push(null);
      found.push(rule);
    }
    return found;
  };
  return { deny: placed("deny"), ask: placed("ask"), allow: placed("allow") };
}

/**
 * The edits that turn a rule into `rule` in `list`. In its own list it is
 * replaced where it stands, since the order matters for a rule that starts
 * with `!`; otherwise it leaves the one list and joins the end of the other.
 */
export function ruleEdits(target: RuleTarget, list: RuleList, rule: string): JsonEdit[] {
  const here = ["permissions", target.list, target.index];
  if (list === target.list) return [{ op: "set", path: here, value: rule }];
  return [
    { op: "remove", path: here },
    { op: "arrayAdd", path: ["permissions", list], value: rule },
  ];
}

/**
 * The edit that takes one rule out. A text that stands more than once is
 * removed at its place only, so that the others stay.
 */
export function removeEdit(value: JsonValue | undefined, list: RuleList, index: number, rule: string): JsonEdit {
  const twice = rulesIn(value, list).filter((item) => item.rule === rule).length > 1;
  return twice ? { op: "remove", path: ["permissions", list, index] } : { op: "arrayRemove", path: ["permissions", list], value: rule };
}

/**
 * What a change to a rule is called, on screen and in History: it never names
 * a rule that holds a credential.
 */
export function changeSummary(target: RuleTarget, list: RuleList, rule: string): string {
  if (target.secret) return `Changed ${target.list === "deny" ? "a" : "an"} ${target.list} rule that holds a credential`;
  if (rule === target.rule) return `Moved the rule ${rule} from ${target.list} to ${list}`;
  if (list === target.list) return `Changed the ${list} rule ${target.rule} to ${rule}`;
  return `Changed the ${target.list} rule ${target.rule} to the ${list} rule ${rule}`;
}
