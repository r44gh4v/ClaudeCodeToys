/**
 * The interface as the browser tests use it: built once, as the shipped app has it, and served to
 * every test. A dev server would hand each of them the source as hundreds of separate files.
 */
import fs from "node:fs";
import path from "node:path";
import { defineConfig, mergeConfig, type Plugin } from "vite";
import base from "./vite.config";

/** Parts of the app that a test reads for itself, at `/for-tests/<name>.js`. */
const forTests = {
  "for-tests/pages": path.resolve(import.meta.dirname, "src/navigation/pages.ts"),
  "for-tests/design-system": path.resolve(import.meta.dirname, "src/design-system/index.ts"),
};

/** The accessibility rules, at the address where a dev server has them too (tests/a11y/audit-in-page.js). */
const axe: Plugin = {
  name: "cct-axe",
  configurePreviewServer(server) {
    const file = "/node_modules/axe-core/axe.min.js";
    server.middlewares.use(file, (_request, response) => {
      response.setHeader("content-type", "text/javascript");
      fs.createReadStream(path.join(import.meta.dirname, file)).pipe(response);
    });
  },
};

const port = Number(process.env.CCT_WEB_PORT);

export default mergeConfig(
  base,
  defineConfig({
    plugins: [axe],
    // One folder for each port, so that runs at the same time do not replace each other's files.
    build: {
      outDir: `node_modules/.e2e-${port}`,
      reportCompressedSize: false,
      rollupOptions: {
        input: { index: path.resolve(import.meta.dirname, "index.html"), ...forTests },
        preserveEntrySignatures: "exports-only",
        output: { entryFileNames: ({ name }) => (name in forTests ? "[name].js" : "assets/[name]-[hash].js") },
      },
    },
    preview: { port, strictPort: true, host: "127.0.0.1" },
  }),
);
