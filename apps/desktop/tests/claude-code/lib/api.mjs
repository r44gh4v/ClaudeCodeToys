// A small stand-in for the API Claude Code talks to, on 127.0.0.1, so that a
// session runs without an account. It follows the public Messages API
// reference, answers with a short text of its own and reports the token counts
// the trial chooses.
import http from "node:http";

const COUNTS = { input: 1000, output: 50, cacheRead: 300, cacheWrite: 20 };

const wireUsage = (usage, output) => ({
  input_tokens: usage.input,
  output_tokens: output,
  cache_read_input_tokens: usage.cacheRead,
  cache_creation_input_tokens: usage.cacheWrite,
});

function sendEvents(response, model, id, block, usage) {
  response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
  const event = (type, data) => response.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`);
  const tool = block.type === "tool_use";
  event("message_start", { message: { id, type: "message", role: "assistant", model, content: [], stop_reason: null, stop_sequence: null, usage: wireUsage(usage, 1) } });
  event("content_block_start", { index: 0, content_block: tool ? { ...block, input: {} } : { type: "text", text: "" } });
  event("content_block_delta", { index: 0, delta: tool ? { type: "input_json_delta", partial_json: JSON.stringify(block.input) } : { type: "text_delta", text: block.text } });
  event("content_block_stop", { index: 0 });
  event("message_delta", { delta: { stop_reason: tool ? "tool_use" : "end_turn", stop_sequence: null }, usage: { output_tokens: usage.output } });
  event("message_stop", {});
  response.end();
}

/** The text of every user and assistant message of a request. */
export function textsOf(body) {
  const texts = [];
  for (const message of body.messages ?? []) {
    const blocks = typeof message.content === "string" ? [{ type: "text", text: message.content }] : message.content;
    for (const block of blocks ?? []) if (block.type === "text") texts.push(block.text);
  }
  return texts;
}

/** Whether this request is for the conversation itself. Claude Code also asks small things on the side, without tools. */
const isConversation = (body) => Array.isArray(body.tools) && body.tools.length > 0;

/**
 * Starts the stand-in. `queue` holds replies for the conversation in order,
 * each `{ text }` or `{ tool: { name, input } }` with optional `usage`; when it
 * is empty a short text with the usual counts is sent.
 */
export async function startApi() {
  const api = { queue: [], requests: [], replies: [] };
  let count = 0;
  const server = http.createServer((request, response) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const path = new URL(request.url, "http://127.0.0.1").pathname;
      const json = (status, value) => {
        response.writeHead(status, { "content-type": "application/json" });
        response.end(JSON.stringify(value));
      };
      let body;
      try {
        body = JSON.parse(Buffer.concat(chunks).toString("utf8") || "{}");
      } catch {
        return json(400, { type: "error", error: { type: "invalid_request_error", message: "not JSON" } });
      }
      if (request.method === "POST" && path === "/v1/messages/count_tokens") return json(200, { input_tokens: 10 });
      if (request.method !== "POST" || path !== "/v1/messages") return json(404, { type: "error", error: { type: "not_found_error", message: "not part of this stand-in" } });

      count += 1;
      const conversation = isConversation(body);
      // Side requests report nothing, so that they cannot blur the counts.
      const step = (conversation ? api.queue.shift() : null) ?? {};
      const usage = conversation ? { ...COUNTS, ...step.usage } : { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 };
      const id = `msg_trial_${process.pid}_${Date.now()}_${count}`;
      const block = step.tool ? { type: "tool_use", id: `toolu_trial_${count}`, name: step.tool.name, input: step.tool.input } : { type: "text", text: step.text ?? "A short answer from the trial." };
      api.requests.push({ path, body, headers: request.headers, conversation });
      if (conversation) api.replies.push({ model: body.model, usage });
      if (body.stream) return sendEvents(response, body.model, id, block, usage);
      return json(200, { id, type: "message", role: "assistant", model: body.model, content: [block], stop_reason: step.tool ? "tool_use" : "end_turn", stop_sequence: null, usage: wireUsage(usage, usage.output) });
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  api.url = `http://127.0.0.1:${server.address().port}`;
  api.close = () => new Promise((resolve) => (server.closeAllConnections(), server.close(resolve)));
  return api;
}
