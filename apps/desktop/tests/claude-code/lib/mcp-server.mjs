// A very small MCP server over standard input and output, for the trials. It
// writes down how it was started. With "silent" it never answers.
import fs from "node:fs";
import readline from "node:readline";

const [mode, ...args] = process.argv.slice(2);
if (process.env.CCT_SEEN) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => key.startsWith("CCT_VALUE_")));
  fs.writeFileSync(process.env.CCT_SEEN, JSON.stringify({ args, env }));
}

readline.createInterface({ input: process.stdin }).on("line", (line) => {
  if (mode === "silent") return;
  const { id, method, params } = JSON.parse(line);
  if (id === undefined) return;
  const result =
    method === "initialize"
      ? { protocolVersion: params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: "trial", version: "1.0.0" } }
      : method === "tools/list"
        ? { tools: [] }
        : {};
  process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", id, result })}\n`);
});
// The client closes the pipe when it is done; a silent server would stay.
process.stdin.on("end", () => process.exit(0));
