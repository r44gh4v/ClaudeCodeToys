/**
 * The typed backend client. This is the only way the frontend talks to the
 * backend: features call `backend.call("command_name", args)` and get the
 * result type the contract declares. Raw `invoke` is never used elsewhere.
 */
import { bridgeTransport } from "./bridge";
import type { Commands, StreamEvent, StreamRequest } from "./generated/contract";
import { tauriTransport } from "./tauri";
import type { Transport } from "./transport";

export * from "./generated/contract";
export { BackendError, toBackendError } from "./transport";

export type CommandName = keyof Commands;
export type CommandArgs<K extends CommandName> = Commands[K]["args"];
export type CommandResult<K extends CommandName> = Commands[K]["result"];

export interface Backend {
  /** Which transport is in use; shown in the About panel. */
  readonly kind: Transport["kind"];
  call<K extends CommandName>(
    cmd: K,
    ...args: CommandArgs<K> extends null ? [] : [CommandArgs<K>]
  ): Promise<CommandResult<K>>;
  /** Same as `call`, with the arguments always passed. For generic helpers. */
  request<K extends CommandName>(cmd: K, args: CommandArgs<K>): Promise<CommandResult<K>>;
  stream(request: StreamRequest, onEvent: (event: StreamEvent) => void): Promise<void>;
}

export function createBackend(transport: Transport): Backend {
  return {
    kind: transport.kind,
    call(cmd, ...args) {
      return transport.call(cmd, args[0] ?? null) as Promise<CommandResult<typeof cmd>>;
    },
    request(cmd, args) {
      return transport.call(cmd, args ?? null) as Promise<CommandResult<typeof cmd>>;
    },
    stream(request, onEvent) {
      return transport.stream(request, onEvent);
    },
  };
}

function detectTransport(): Transport {
  const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  return inTauri ? tauriTransport : bridgeTransport;
}

let current: Backend = createBackend(detectTransport());

/** The backend in use. Tests replace it with `setBackend`. */
export const backend: Backend = {
  get kind() {
    return current.kind;
  },
  call(cmd, ...args) {
    return current.call(cmd, ...args);
  },
  request(cmd, args) {
    return current.request(cmd, args);
  },
  stream(request, onEvent) {
    return current.stream(request, onEvent);
  },
};

/** Replaces the backend, for tests. Returns a function that restores it. */
export function setBackend(replacement: Backend): () => void {
  const previous = current;
  current = replacement;
  return () => {
    current = previous;
  };
}
