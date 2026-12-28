/**
 * The last connection check for each environment and project. It is kept
 * for as long as the app is open, so leaving the page and coming back
 * still shows the result with the time it was taken. A check is never
 * started by itself: it starts the servers.
 */
import { BackendError, type EnvironmentId, type McpConnectionReport, backend } from "@/lib/ipc";
import { newRunId } from "@/lib/run-id";

function keyOf(environment: EnvironmentId, projectRoot: string | null): string {
  return `${environment}\u0000${projectRoot ?? ""}`;
}

class ConnectionChecks {
  private reports = $state<Record<string, McpConnectionReport>>({});
  /** The place a check is running for, if any. */
  running = $state<string | null>(null);
  error = $state<{ key: string; message: string } | null>(null);
  private runId: string | null = null;

  latest(environment: EnvironmentId, projectRoot: string | null): McpConnectionReport | null {
    return this.reports[keyOf(environment, projectRoot)] ?? null;
  }

  isRunning(environment: EnvironmentId, projectRoot: string | null): boolean {
    return this.running === keyOf(environment, projectRoot);
  }

  failure(environment: EnvironmentId, projectRoot: string | null): string | null {
    const key = keyOf(environment, projectRoot);
    return this.error?.key === key ? this.error.message : null;
  }

  async run(environment: EnvironmentId, projectRoot: string | null): Promise<void> {
    if (this.running !== null) return;
    const key = keyOf(environment, projectRoot);
    this.running = key;
    this.error = null;
    const runId = newRunId();
    this.runId = runId;
    try {
      const report = await backend.call("mcp_check_connections", { environment, projectRoot, runId, confirmed: true });
      this.reports = { ...this.reports, [key]: report };
    } catch (error) {
      // Stopped on request: there is nothing to report.
      if (!(error instanceof BackendError && error.code === "CANCELLED")) {
        this.error = { key, message: error instanceof BackendError ? error.message : "The check could not be run." };
      }
    } finally {
      this.running = null;
      this.runId = null;
    }
  }

  /** Stops the running check, with the servers it started. */
  async cancel(): Promise<void> {
    const key = this.running;
    if (key === null || this.runId === null) return;
    try {
      await backend.call("run_cancel", { id: this.runId });
    } catch (error) {
      this.error = { key, message: error instanceof BackendError ? error.message : "The check could not be stopped." };
    }
  }
}

export const connectionChecks = new ConnectionChecks();
