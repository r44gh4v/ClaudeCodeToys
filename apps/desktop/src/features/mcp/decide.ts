import type { ConfigScope, McpRejection } from "@/lib/ipc";

/** What approving a turned-off project server takes. */
export interface Approval {
  /** Why it cannot be approved from here, when it cannot. */
  blocked: string | null;
  /** Settings levels that list it as turned off, to take it out of. */
  unreject: ConfigScope[];
  /** Claude Code's own record turns it off; only Claude Code can forget that. */
  askAgain: boolean;
}

export function approvalOf(rejectedIn: readonly McpRejection[]): Approval {
  const unreject = rejectedIn.filter((place): place is Exclude<McpRejection, "claude-record"> => place !== "claude-record");
  const askAgain = rejectedIn.includes("claude-record");
  let blocked: string | null = null;
  if (rejectedIn.includes("managed")) blocked = "Your organisation turns this server off.";
  else if (askAgain) blocked = "Claude Code remembers that you turned it down. Choose \"Ask me again\" and it asks the next time it starts in this project.";
  return { blocked, unreject, askAgain: askAgain && !rejectedIn.includes("managed") };
}
