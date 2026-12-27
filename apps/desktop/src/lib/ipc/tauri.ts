import { Channel, invoke } from "@tauri-apps/api/core";
import type { StreamEvent, StreamRequest } from "./generated/contract";
import { type Transport, toBackendError } from "./transport";

/** Talks to the Rust backend through Tauri IPC. */
export const tauriTransport: Transport = {
  kind: "tauri",

  async call(cmd, args) {
    try {
      return await invoke("cct_call", { request: { cmd, args } });
    } catch (thrown) {
      throw toBackendError(thrown);
    }
  },

  async stream(request: StreamRequest, onEvent: (event: StreamEvent) => void) {
    const channel = new Channel<StreamEvent>();
    channel.onmessage = onEvent;
    try {
      await invoke("cct_stream", { request, onEvent: channel });
    } catch (thrown) {
      throw toBackendError(thrown);
    }
  },
};
