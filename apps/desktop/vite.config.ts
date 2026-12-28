import path from "node:path";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vitest/config";
import { devBridge } from "./dev-bridge";

const host = process.env.TAURI_DEV_HOST;

// Automated tests run their own bridge and dev server on other ports, with
// `CCT_BRIDGE_HANDOFF` and `CCT_WEB_PORT`, so they cannot reach a bridge
// that is connected to the real machine.
// A file name in this folder, never a path to somewhere else.
const handoff = path.join(import.meta.dirname, path.basename(process.env.CCT_BRIDGE_HANDOFF ?? ".dev-bridge.json"));

export default defineConfig({
  plugins: [tailwindcss(), svelte(), devBridge(handoff)],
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
