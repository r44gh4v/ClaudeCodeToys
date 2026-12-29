import fs from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import type { Plugin } from "vite";

/**
 * Whether a request to `/__cct` comes from the app's own page or from a
 * script on this computer. The proxy adds the bridge's token, so what a web
 * page elsewhere can send must be turned away here: such a page cannot send
 * `application/json` without asking first, and it cannot name our origin.
 */
function fromThisApp(request: IncomingMessage): boolean {
  const type = (request.headers["content-type"] ?? "").split(";")[0]?.trim().toLowerCase();
  const origin = request.headers.origin;
  return request.method === "POST" && type === "application/json" && (origin === undefined || origin === `http://${request.headers.host}`);
}

/** Which copy of the sample data a browser test works on. A bridge to a real machine ignores these. */
function sample(request: IncomingMessage): Record<string, string> {
  const named = ["x-cct-session", "x-cct-sample"].map((name) => [name, request.headers[name]]);
  return Object.fromEntries(named.filter((entry): entry is [string, string] => typeof entry[1] === "string"));
}

export async function forward(handoff: string, request: IncomingMessage, response: ServerResponse): Promise<void> {
  if (!fromThisApp(request)) {
    response.statusCode = 403;
    response.end("The development bridge answers only the app's own page.");
    return;
  }
  // Only the bridge's own two calls are passed on, by names written here.
  const route = ["/call", "/stream"].find((known) => known === request.url);
  if (!route) {
    response.statusCode = 404;
    response.end("The development bridge has no such call.");
    return;
  }
  try {
    const { url, token } = JSON.parse(fs.readFileSync(handoff, "utf8")) as { url: string; token: string };
    const chunks: Buffer[] = [];
    for await (const chunk of request) chunks.push(chunk as Buffer);
    // The bridge listens on this computer only, so the file gives no more than a port.
    const upstream = await fetch(`http://127.0.0.1:${Number(new URL(url).port)}${route}`, {
      method: "POST",
      headers: { "content-type": "application/json", "x-cct-token": token, ...sample(request) },
      body: Buffer.concat(chunks),
    });
    response.statusCode = upstream.status;
    response.setHeader("content-type", upstream.headers.get("content-type") ?? "application/json");
    response.setHeader("cache-control", "no-store");
    if (upstream.body) {
      for await (const chunk of upstream.body) response.write(chunk);
    }
    response.end();
  } catch (error) {
    response.statusCode = 502;
    response.end(`The development bridge is not reachable (${String(error)}). Start it with: pnpm dev:bridge`);
  }
}

/**
 * Forwards `/__cct/*` to the development bridge (see crates/devbridge),
 * adding its token. The bridge writes the handoff file when it starts.
 * Only Vite's own servers do this; the shipped app talks to Tauri directly.
 */
export function devBridge(handoff: string): Plugin {
  const answer = (request: IncomingMessage, response: ServerResponse) => void forward(handoff, request, response);
  return {
    name: "cct-dev-bridge",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/__cct", answer);
    },
    // The browser tests use the built interface (vite.e2e.config.ts).
    configurePreviewServer(server) {
      server.middlewares.use("/__cct", answer);
    },
  };
}
