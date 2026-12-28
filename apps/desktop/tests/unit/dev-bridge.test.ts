// @vitest-environment node
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import type { AddressInfo } from "node:net";
import { forward } from "../../dev-bridge";

const listen = (server: http.Server) => new Promise<string>((done) => server.listen(0, "127.0.0.1", () => done(`http://127.0.0.1:${(server.address() as AddressInfo).port}`)));

const reached: string[] = [];
const bridge = http.createServer((request, response) => {
  reached.push(String(request.headers["x-cct-token"]));
  response.end("{}");
});
const handoff = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "cct-bridge-")), "handoff.json");
const proxy = http.createServer((request, response) => void forward(handoff, request, response));
let address = "";

beforeAll(async () => {
  fs.writeFileSync(handoff, JSON.stringify({ url: await listen(bridge), token: "t" }));
  address = await listen(proxy);
});
afterAll(() => {
  bridge.close();
  proxy.close();
  fs.rmSync(path.dirname(handoff), { recursive: true, force: true });
});

const send = (headers: Record<string, string>, method = "POST") => fetch(`${address}/call`, { method, headers, body: method === "POST" ? "{}" : undefined });

it("turns away what a page from somewhere else can send", async () => {
  const refused = [
    send({ "content-type": "text/plain", origin: "https://example.org" }),
    send({ "content-type": "application/json", origin: "https://example.org" }),
    send({ "content-type": "application/json", origin: "null" }),
    send({ "content-type": "application/x-www-form-urlencoded" }),
    send({}, "GET"),
  ];
  for (const response of await Promise.all(refused)) expect(response.status).toBe(403);
  expect(reached).toEqual([]);
});

it("passes on only the bridge's own calls", async () => {
  const response = await fetch(`${address}/health?x=1`, { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
  expect(response.status).toBe(404);
  expect(reached).toEqual([]);
});

it("forwards the app's own page and local scripts", async () => {
  expect((await send({ "content-type": "application/json", origin: address })).status).toBe(200);
  expect((await send({ "content-type": "application/json" })).status).toBe(200);
  expect(reached).toEqual(["t", "t"]);
});
