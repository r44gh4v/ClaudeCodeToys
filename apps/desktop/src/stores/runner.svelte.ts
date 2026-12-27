/**
 * Runs Claude Code management commands (plugins, marketplaces, MCP) and
 * shows their output as it arrives. The backend only accepts commands on
 * its allow-list; this store is the single place the frontend starts one.
 */
import { BackendError, type StreamEvent, type StreamRequest, backend } from "@/lib/ipc";
import { refreshAll } from "@/lib/query";
import { session } from "./session.svelte";

export interface RunLine {
  stream: "out" | "err";
  text: string;
}

export interface Run {
  /** What the user asked for, e.g. "Installing formatter". */
  title: string;
  /** The command as run, with secrets masked. */
  commandLine: string;
  lines: RunLine[];
  status: "running" | "succeeded" | "failed";
  /** Why it failed, when it did not just exit with an error code. */
  error: string | null;
  exitCode: number | null;
}

class Runner {
  /** The run shown in the dialog, if any. */
  current = $state<Run | null>(null);

  get busy(): boolean {
    return this.current?.status === "running";
  }

  /**
   * Runs `claude <args>` in the active environment. Resolves true when the
   * command exits successfully. Every view is refreshed afterwards.
   */
  run(title: string, args: string[], options: { cwd?: string | null } = {}): Promise<boolean> {
    return this.start(title, `claude ${args.join(" ")}`, { cmd: "claude_manage", args: { environment: session.environment, args, cwd: options.cwd ?? null } });
  }

  /**
   * Starts any streaming operation of the backend and shows its output. The
   * backend reports the command lines it runs, with secrets masked.
   */
  async start(title: string, commandLine: string, request: StreamRequest): Promise<boolean> {
    if (this.busy) return false;
    const run: Run = { title, commandLine, lines: [], status: "running", error: null, exitCode: null };
    this.current = run;
    const live = this.current;

    const onEvent = (event: StreamEvent) => {
      switch (event.type) {
        case "started":
          // An operation of several commands shows each one as it starts.
          if (live.lines.length > 0) live.lines.push({ stream: "out", text: `$ ${event.commandLine}` });
          else live.commandLine = event.commandLine;
          break;
        case "stdout":
          live.lines.push({ stream: "out", text: event.line });
          break;
        case "stderr":
          live.lines.push({ stream: "err", text: event.line });
          break;
        case "exit":
          live.exitCode = event.code;
          live.status = event.success ? "succeeded" : "failed";
          break;
        case "failed":
          live.status = "failed";
          live.error = event.error.message;
          break;
      }
    };

    try {
      await backend.stream(request, onEvent);
    } catch (error) {
      live.status = "failed";
      live.error = error instanceof BackendError ? error.message : "The command could not be started.";
    }
    if (live.status === "running") {
      live.status = "failed";
      live.error = "The command ended without reporting a result.";
    }
    await refreshAll();
    return live.status === "succeeded";
  }

  dismiss(): void {
    if (!this.busy) this.current = null;
  }
}

export const runner = new Runner();
