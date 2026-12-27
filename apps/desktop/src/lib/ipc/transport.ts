import type { ApiError, StreamEvent, StreamRequest } from "./generated/contract";

/**
 * How requests reach the backend. The desktop app uses Tauri IPC; the
 * browser-based development and test setup uses the HTTP bridge. Nothing
 * outside this folder knows which one is in use.
 */
export interface Transport {
  readonly kind: "tauri" | "bridge";
  call(cmd: string, args: unknown): Promise<unknown>;
  stream(request: StreamRequest, onEvent: (event: StreamEvent) => void): Promise<void>;
}

/** A failure reported by the backend, carrying the contract's error shape. */
export class BackendError extends Error {
  readonly code: ApiError["code"];
  readonly detail: string | null;
  readonly retryable: boolean;

  constructor(error: ApiError) {
    super(error.message);
    this.name = "BackendError";
    this.code = error.code;
    this.detail = error.detail ?? null;
    this.retryable = error.retryable;
  }
}

export function isApiError(value: unknown): value is ApiError {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as ApiError).code === "string" &&
    typeof (value as ApiError).message === "string"
  );
}

/** Turns anything thrown by a transport into a BackendError. */
export function toBackendError(thrown: unknown): BackendError {
  if (thrown instanceof BackendError) return thrown;
  if (isApiError(thrown)) return new BackendError(thrown);
  const detail = thrown instanceof Error ? thrown.message : String(thrown);
  return new BackendError({
    code: "INTERNAL",
    message: "ClaudeCodeToys could not reach its backend.",
    detail,
    retryable: true,
  });
}
