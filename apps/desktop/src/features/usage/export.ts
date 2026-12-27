/** The usage figures as a CSV table, for a spreadsheet. */
import type { TokenTotals, UsageSummary } from "@/lib/ipc";

/** One CSV field. A leading `=`, `+`, `-` or `@` would run as a formula in a spreadsheet. */
function field(value: string | number): string {
  const text = String(value);
  const safe = typeof value === "string" && /^[=+\-@\t\r]/.test(text) ? `'${text}` : text;
  return /[",\r\n]/.test(safe) ? `"${safe.replaceAll('"', '""')}"` : safe;
}

const counts = (tokens: TokenTotals) => [tokens.input, tokens.output, tokens.cacheRead, tokens.cacheWrite];

export function usageCsv(usage: UsageSummary): string {
  const rows: (string | number)[][] = [["Group", "Name", "Input", "Output", "Read from cache", "Written to cache", "Responses", "Sessions"]];
  for (const day of usage.days) rows.push(["Day", day.date, ...counts(day.tokens), day.messages, day.sessions]);
  for (const model of usage.models) rows.push(["Model", model.model, ...counts(model.tokens), model.messages, ""]);
  for (const project of usage.projects) rows.push(["Project", project.path, ...counts(project.tokens), project.messages, project.sessions]);
  return rows.map((row) => `${row.map(field).join(",")}\r\n`).join("");
}
