/**
 * Runs Claude Code management commands (plugins, marketplaces, MCP) and
 * shows their output as it arrives. The backend only accepts commands on
 * its allow-list; this store is the single place the frontend starts one.
 */
import { keepFocus } from "@/lib/focus-return";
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

/** The titles of a run that is over. */
export interface Ended {
  succeeded: string;
  failed: string;
}

/** How often output that has arrived is added to the dialog. */
const FLUSH_EVERY_MS = 50;

class Runner {
  /** The run shown in the dialog, if any. */
  current = $state<Run | null>(null);
  /** Shows the output of that run that has arrived and waits to be drawn. */
  #flush: () => void = () => {};

  get busy(): boolean {
    return this.current?.status === "running";
  }

  /**
   * Runs `claude <args>` in the active environment. Resolves true when the
   * command exits successfully. Every view is refreshed afterwards. `ended`
   * is as for `start`.
   */
  run(title: string, args: string[], options: { cwd?: string | null; confirmed?: boolean; ended?: Ended } = {}): Promise<boolean> {
    // An argument can carry a credential, so only the command's name is shown
    // until the backend reports the whole line, masked.
    return this.start(title, `claude ${args.slice(0, 2).join(" ")} …`, { cmd: "claude_manage", args: { environment: session.environment, args, cwd: options.cwd ?? null, confirmed: options.confirmed ?? false } }, options.ended);
  }

  /**
   * Starts any streaming operation of the backend and shows its output. The
   * backend reports the command lines it runs, with secrets masked. `ended`
   * gives the title to show once the command is over, where the running one
   * ("Updating ...") would then read as unfinished.
   */
  async start(title: string, commandLine: string, request: StreamRequest, ended?: Ended): Promise<boolean> {
    if (this.busy) return false;
    // Stopping an MCP change between removing and adding would lose the server,
    // and stopping an update can leave claude unable to start: neither has a
    // name to cancel it by.
    const id = request.cmd === "claude_manage" ? newRunId() : null;
    const sent: StreamRequest = request.cmd === "claude_manage" ? { cmd: request.cmd, args: { ...request.args, runId: id } } : request;
    const run: Run = { title, commandLine, lines: [], status: "running", error: null, exitCode: null, id, cancelling: false };
    const focused = document.activeElement;
    this.current = run;
    const live = this.current;

    // Output can arrive faster than it can be drawn: adding each line by itself
    // lays the whole log out again, and a few thousand lines stop the window.
    let waiting: RunLine[] = [];
    let timer: ReturnType<typeof setTimeout> | undefined;
    const flush = () => {
      clearTimeout(timer);
      timer = undefined;
      if (waiting.length === 0) return;
      // One by one: a very large burst is too many arguments for one call.
      for (const line of waiting) live.lines.push(line);
      waiting = [];
    };
    this.#flush = flush;
    const add = (stream: RunLine["stream"], text: string) => {
      waiting.push({ stream, text });
      timer ??= setTimeout(flush, FLUSH_EVERY_MS);
    };

    const onEvent = (event: StreamEvent) => {
      switch (event.type) {
        case "started":
          // An operation of several commands shows each one as it starts.
          if (live.lines.length + waiting.length > 0) add("out", `$ ${event.commandLine}`);
          else live.commandLine = event.commandLine;
          break;
        case "stdout":
          add("out", event.line);
          break;
        case "stderr":
          add("err", event.line);
          break;
        case "exit":
          flush();
          live.exitCode = event.code;
          live.status = event.success ? "succeeded" : "failed";
          break;
        case "failed":
          flush();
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
    flush();
    if (live.status === "running") {
      live.status = "failed";
      live.error = "The command ended without reporting a result.";
    }
    if (ended) live.title = ended[live.status === "succeeded" ? "succeeded" : "failed"];
    await refreshAll();
    if (live.status === "succeeded") keepFocus(focused);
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
      // What arrived before stays above it.
      this.#flush();
      run.lines.push({ stream: "err", text: error instanceof BackendError ? error.message : "The command could not be stopped." });
    }
  }

  dismiss(): void {
    if (!this.busy) this.current = null;
  }
}

export const runner = new Runner();
