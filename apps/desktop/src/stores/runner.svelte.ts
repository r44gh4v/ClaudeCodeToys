/**
 * Runs Claude Code management commands (plugins, marketplaces, MCP) and
 * shows their output as it arrives. The backend only accepts commands on
 * its allow-list; this store is the single place the frontend starts one.
 */
import { BackendError, type StreamEvent, type StreamRequest, backend } from "@/lib/ipc";
import { refreshAll } from "@/lib/query";
import { newRunId } from "@/lib/run-id";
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
  /** The name to cancel it by. Null when it must not be stopped part-way. */
  id: string | null;
  /** The user asked to stop it and it has not ended yet. */
  cancelling: boolean;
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
    // An argument can carry a credential, so only the command's name is shown
    // until the backend reports the whole line, masked.
    return this.start(title, `claude ${args.slice(0, 2).join(" ")} …`, { cmd: "claude_manage", args: { environment: session.environment, args, cwd: options.cwd ?? null } });
  }

  /**
   * Starts any streaming operation of the backend and shows its output. The
   * backend reports the command lines it runs, with secrets masked.
   */
  async start(title: string, commandLine: string, request: StreamRequest): Promise<boolean> {
    if (this.busy) return false;
    // Changing an MCP server removes it and adds it again: stopping between
    // the two would lose it, so that one has no name to cancel it by.
    const cancellable = request.cmd === "claude_manage" || request.cmd === "claude_update";
    const id = cancellable ? newRunId() : null;
    const sent: StreamRequest =
      request.cmd === "claude_manage"
        ? { cmd: request.cmd, args: { ...request.args, runId: id } }
        : request.cmd === "claude_update"
          ? { cmd: request.cmd, args: { ...request.args, runId: id } }
          : request;
    const run: Run = { title, commandLine, lines: [], status: "running", error: null, exitCode: null, id, cancelling: false };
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
      await backend.stream(sent, onEvent);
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

  /** Stops the running command, with everything it started. */
  async cancel(): Promise<void> {
    const run = this.current;
    if (!run?.id || run.status !== "running" || run.cancelling) return;
    run.cancelling = true;
    try {
      await backend.call("run_cancel", { id: run.id });
    } catch (error) {
      run.cancelling = false;
      run.lines.push({ stream: "err", text: error instanceof BackendError ? error.message : "The command could not be stopped." });
    }
  }

  dismiss(): void {
    if (!this.busy) this.current = null;
  }
}

export const runner = new Runner();
