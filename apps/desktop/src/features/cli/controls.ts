import type { ValueSpec } from "@/lib/ipc";

/** The control an option is chosen with on the Launch options page. */
export type OptionControl = "flag" | "flag-value" | "list" | "choice" | "number" | "text";

export function controlFor(value: ValueSpec | null | undefined): OptionControl {
  const type = value?.valueType;
  // A flag that may or may not take a value, or whose shape is not known.
  if (!type || type.type === "unknown" || type.type === "optional-string") return "flag-value";
  if (type.type === "boolean") return "flag";
  if (type.type === "list") return "list";
  if (type.type === "enum") return "choice";
  if (type.type === "number" || type.type === "integer") return "number";
  return "text";
}
