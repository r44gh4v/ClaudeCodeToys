import type { StreamEvent, StreamRequest } from "./generated/contract";
import { type Transport, isApiError, toBackendError } from "./transport";

/**
 * Talks to the development bridge through the Vite dev server, which
 * forwards `/__cct/*` and adds the bridge token. Used in a plain browser
 * during development and in UI tests. Never used by the desktop app.
 */
export const bridgeTransport: Transport = {
  kind: "bridge",

  async call(cmd, args) {
    let payload: unknown;
    try {
      const response = await fetch("/__cct/call", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ cmd, args }),
      });
      if (!response.ok) {
        throw new Error(`The development bridge answered ${response.status}. Is \`pnpm dev:bridge\` running?`);
      }
      payload = await response.json();
    } catch (thrown) {
      throw toBackendError(thrown);
    }
    const body = payload as { ok?: unknown; error?: unknown };
    if (isApiError(body.error)) throw toBackendError(body.error);
    return body.ok;
  },

  async stream(request: StreamRequest, onEvent: (event: StreamEvent) => void) {
    try {
      const response = await fetch("/__cct/stream", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(request),
      });
      if (!response.ok || !response.body) {
        throw new Error(`The development bridge answered ${response.status}.`);
      }
      const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
      let buffered = "";
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buffered += value;
        let newline = buffered.indexOf("\n");
        while (newline >= 0) {
          const line = buffered.slice(0, newline).trim();
          buffered = buffered.slice(newline + 1);
          if (line) onEvent(JSON.parse(line) as StreamEvent);
          newline = buffered.indexOf("\n");
        }
      }
    } catch (thrown) {
      throw toBackendError(thrown);
    }
  },
};
