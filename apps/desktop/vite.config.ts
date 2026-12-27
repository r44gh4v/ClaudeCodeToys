import fs from "node:fs";
import path from "node:path";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";

const host = process.env.TAURI_DEV_HOST;

/**
 * Forwards `/__cct/*` to the development bridge (see crates/devbridge),
 * adding its token. The bridge writes `.dev-bridge.json` when it starts.
 * Only the dev server does this; production builds talk to Tauri directly.
 *
 * Automated tests run their own bridge and dev server on other ports, with
 * `CCT_BRIDGE_HANDOFF` and `CCT_WEB_PORT`, so they cannot reach a bridge
 * that is connected to the real machine.
 */
function devBridge(): Plugin {
  const handoff = path.resolve(import.meta.dirname, process.env.CCT_BRIDGE_HANDOFF ?? ".dev-bridge.json");
  return {
    name: "cct-dev-bridge",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/__cct", async (request, response) => {
        try {
          const { url, token } = JSON.parse(fs.readFileSync(handoff, "utf8")) as { url: string; token: string };
          const chunks: Buffer[] = [];
          for await (const chunk of request) chunks.push(chunk as Buffer);
          const upstream = await fetch(url + (request.url ?? "/"), {
            method: request.method,
            headers: { "content-type": "application/json", "x-cct-token": token },
            body: request.method === "GET" ? undefined : Buffer.concat(chunks),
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
      });
    },
  };
}

export default defineConfig({
  plugins: [tailwindcss(), svelte(), devBridge()],
  resolve: {
    alias: { "@": path.resolve(import.meta.dirname, "src") },
    conditions: process.env.VITEST ? ["browser"] : undefined,
  },
  // Vite allows one dev server per cache folder. Test servers get their own, so that the browser
  // tests can run while `pnpm dev` is open, or in several groups at once.
  cacheDir: process.env.CCT_WEB_PORT ? `node_modules/.vite-${process.env.CCT_WEB_PORT}` : "node_modules/.vite",
  clearScreen: false,
  server: {
    port: Number(process.env.CCT_WEB_PORT ?? 1420),
    strictPort: true,
    host: host || "127.0.0.1",
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    chunkSizeWarningLimit: 900,
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./tests/setup.ts"],
    include: ["src/**/*.test.ts", "tests/unit/**/*.test.ts"],
  },
});
