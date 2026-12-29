/**
 * The long pages with as much in them as years of use leaves behind.
 *
 * The sample backend's answers are multiplied on their way to the page, so
 * nothing is stored. Each test prints how long the page took to draw and,
 * where it has a filter, how long typing took to show. The limits are far
 * above what was measured (docs/testing/performance.md): they catch a page
 * that has started to grow badly, not a slow machine.
 */
import type { Page } from "@playwright/test";
import { expect, openAllCategories, sidebarLink, test } from "./fixtures";

const LIMIT_MS = 20_000;
test.setTimeout(90_000);

type Answer = Record<string, unknown>;

/** Rewrites what one command answers. */
async function inflate(page: Page, command: string, change: (answer: never, args: never) => unknown) {
  await page.route("**/__cct/call", async (route) => {
    const request = route.request().postDataJSON() as { cmd: string; args: unknown };
    if (request.cmd !== command) return route.fallback();
    const reply = (await (await route.fetch()).json()) as { ok?: unknown };
    await route.fulfill({ json: reply.ok === undefined ? reply : { ok: change(reply.ok as never, request.args as never) } });
  });
}

/** `count` copies of the first item, each given its own identity. */
function many<T>(items: T[], count: number, own: (item: T, n: number) => Partial<T>): T[] {
  expect(items.length).toBeGreaterThan(0);
  return Array.from({ length: count }, (_, n) => ({ ...items[0]!, ...own(items[0]!, n) }));
}

/** Milliseconds from doing something until `done` holds and the page has been drawn. */
async function timed(page: Page, label: string, act: () => Promise<unknown>, done: () => Promise<unknown>) {
  const started = Date.now();
  await act();
  await done();
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve))));
  const ms = Date.now() - started;
  process.stdout.write(`[performance] ${label}: ${ms} ms\n`);
  expect(ms, label).toBeLessThan(LIMIT_MS);
}

/** The click that opens a page. A folded group is opened first, so that only the page is timed. */
async function open(page: Page, name: string) {
  const link = await sidebarLink(page, name);
  return () => link.click();
}

test("History with 10,000 changes", async ({ app }) => {
  await inflate(app, "history_list", (entries: Answer[], args: { limit: number }) =>
    many(entries.length ? entries : [sampleEntry], Math.min(args.limit, 10_000), (_, n) => ({ id: `perf-${n}`, summary: `Perf change ${n}`, batch: null })),
  );
  await timed(app, "History, the first 300", await open(app, "History"), () => expect(app.getByText("Perf change 299", { exact: true })).toBeAttached({ timeout: LIMIT_MS }));
  for (let step = 2; step <= 4; step++) {
    await timed(
      app,
      `History, ${step * 300} listed`,
      () => app.getByRole("button", { name: "Show older changes" }).click(),
      () => expect(app.getByText(`Perf change ${step * 300 - 1}`, { exact: true })).toBeAttached(),
    );
  }
});

const sampleEntry: Answer = {
  id: "x",
  at: "2026-11-01T10:00:00Z",
  file: { environment: "host", path: "/home/me/.claude/settings.json" },
  kind: "modified",
  feature: "settings",
  summary: "x",
  linesAdded: 1,
  linesRemoved: 1,
  batch: null,
};

test("conversations, hundreds listed", async ({ app }) => {
  // The page asks for 50 more at a time. Six times what it asks for stands in for many such steps.
  await inflate(app, "conversations_list", (list: { items: Answer[] }, args: { limit: number }) => ({
    ...list,
    total: 2000,
    items: many(list.items, args.limit * 6, (_, n) => ({ id: `perf-${n}`, project: `/work/perf-${n}` })),
  }));
  await timed(app, "Conversations, 300 listed", await open(app, "Conversations"), () => expect(app.getByText("/work/perf-299", { exact: true })).toBeAttached({ timeout: LIMIT_MS }));
  await timed(
    app,
    "Conversations, 600 listed",
    () => app.getByRole("button", { name: "Show more" }).click(),
    () => expect(app.getByText("/work/perf-599", { exact: true })).toBeAttached(),
  );
});

test("300 skills and commands", async ({ app }) => {
  await inflate(app, "docs_list", (docs: { items: (Answer & { kind: string; file: { path: string } })[] }) => ({
    ...docs,
    items: ["skill", "command"].flatMap((kind) =>
      many(
        docs.items,
        150,
        (item, n) => ({ kind, name: `perf-${kind}-${n}`, file: { ...item.file, path: `/home/me/.claude/perf/${kind}-${n}.md` } }),
      ),
    ),
  }));
  await timed(app, "Skills, 300", await open(app, "Skills and commands"), () => expect(app.getByText("perf-command-149").first()).toBeAttached({ timeout: LIMIT_MS }));
});

test("60 MCP servers", async ({ app }) => {
  await inflate(app, "mcp_list", (mcp: { servers: Answer[] }) => ({ ...mcp, servers: many(mcp.servers, 60, (_, n) => ({ name: `perf-server-${n}` })) }));
  await timed(app, "MCP servers, 60", await open(app, "MCP servers"), () => expect(app.getByText("perf-server-59", { exact: true }).first()).toBeAttached({ timeout: LIMIT_MS }));
});

test("200 projects", async ({ app }) => {
  await inflate(app, "projects_list", (projects: Answer[]) =>
    many(projects, 200, (_, n) => ({ id: `perf-${n}`, name: `perf-project-${n}`, path: `/work/perf-${n}` })),
  );
  await app.reload();
  await timed(app, "Projects, 200", await open(app, "Projects"), () => expect(app.getByText("/work/perf-199", { exact: true }).first()).toBeAttached({ timeout: LIMIT_MS }));
});

test("every advanced setting and 400 variables", async ({ app, backend }) => {
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: {}, advanced: true } });
  await inflate(app, "registry_get", (registry: { entries: (Answer & { kind: string; name: string })[] }, args: { kinds: string[] }) => {
    // The Overview asks for other kinds, which stay as they are.
    if (!args.kinds.includes("setting")) return registry;
    const of = (kind: string) => registry.entries.filter((entry) => entry.kind === kind);
    return {
      ...registry,
      entries: [
        ...registry.entries,
        ...many(of("setting"), 200, (_, n) => ({ id: `setting:perf${n}`, name: `perfSetting${n}`, advanced: true })),
        ...many(registry.entries, 400, (_, n) => ({ kind: "env-var", id: `env-var:PERF_${n}`, name: `PERF_${n}` })),
      ],
    };
  });
  await inflate(app, "settings_overview", (overview: { layers: { scope: string; value: Answer }[] }) => ({
    ...overview,
    layers: overview.layers.map((layer) =>
      layer.scope === "user" ? { ...layer, value: { ...layer.value, env: Object.fromEntries(Array.from({ length: 400 }, (_, n) => [`PERF_${n}`, "1"])) } } : layer,
    ),
  }));
  await app.reload();
  const openSettings = await open(app, "Claude settings");
  await timed(app, "Claude settings, everything shown", async () => (await openSettings(), await openAllCategories(app)), () => expect(app.getByText("perfSetting199").first()).toBeAttached({ timeout: LIMIT_MS }));
  const filter = app.getByRole("searchbox", { name: "Filter settings" });
  await timed(app, "Claude settings, filter typed", () => filter.fill("perfSetting19"), () => expect(app.getByText("perfSetting20", { exact: true })).toHaveCount(0, { timeout: LIMIT_MS }));
  await timed(app, "Claude settings, filter cleared", () => filter.fill(""), () => expect(app.getByText("perfSetting20").first()).toBeAttached({ timeout: LIMIT_MS }));
  // As typed by hand, with advanced settings hidden: every letter of a search brings them in.
  await filter.fill("");
  await app.evaluate(() => {
    (window as unknown as { blocked: number }).blocked = 0;
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) (window as unknown as { blocked: number }).blocked += entry.duration;
    }).observe({ type: "longtask" });
  });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: {}, advanced: false } });
  await app.reload();
  await expect(app.locator("[data-setting]").first()).toBeVisible();
  await expect(app.locator('[data-setting="perfSetting199"]')).toHaveCount(0);
  await app.evaluate(() => {
    (window as unknown as { blocked: number }).blocked = 0;
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) (window as unknown as { blocked: number }).blocked += entry.duration;
    }).observe({ type: "longtask" });
  });
  await timed(app, "Claude settings, typed letter by letter", () => filter.pressSequentially("perfSetting1", { delay: 40 }), () => expect(app.locator('[data-setting="perfSetting199"]')).toBeAttached({ timeout: LIMIT_MS }));
  const blocked = await app.evaluate(() => Math.round((window as unknown as { blocked: number }).blocked));
  process.stdout.write(`[performance] Claude settings, page blocked while typing: ${blocked} ms\n`);
});

test("200 launch options", async ({ app }) => {
  await inflate(app, "registry_get", (registry: { entries: (Answer & { kind: string; name: string; commandPath: string[] })[] }, args: { kinds: string[] }) => {
    if (!args.kinds.includes("cli-option")) return registry;
    const option = registry.entries.find((entry) => entry.kind === "cli-option" && entry.commandPath.length === 0);
    expect(option).toBeDefined();
    const extra = many([option!], 200, (_, n) => ({ id: `cli-option:perf${n}`, name: `--perf-option-${n}`, aliases: [] }));
    return { ...registry, entries: [...registry.entries, ...extra] };
  });
  await app.reload();
  await timed(app, "Launch options, 200 more", await open(app, "Launch options"), () => expect(app.getByText("--perf-option-199", { exact: true }).first()).toBeAttached({ timeout: LIMIT_MS }));
  const filter = app.getByRole("searchbox", { name: "Filter options" });
  await timed(app, "Launch options, filter typed", () => filter.fill("perf-option-19"), () => expect(app.getByText("--perf-option-20", { exact: true })).toHaveCount(0, { timeout: LIMIT_MS }));
});

test("the settings filter waits for a pause in the typing", async ({ app }) => {
  await app.clock.install();
  await app.reload();
  await (await open(app, "Claude settings"))();
  const filter = app.getByRole("searchbox", { name: "Filter settings" });
  await expect(filter).toBeVisible();
  // With the clock held, nothing that waits can happen: the list stays as it was.
  await app.clock.pauseAt(Date.now() + 1000);
  await filter.fill("no such setting");
  await expect(app.getByText("No settings match")).toHaveCount(0);
  await app.clock.runFor(200);
  await expect(app.getByText("No settings match")).toBeVisible();
});

test("nothing is asked of the backend while nobody is doing anything", async ({ app }) => {
  await app.clock.install();
  await app.reload();
  await expect(app.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
  await app.waitForLoadState("networkidle");
  let calls = 0;
  app.on("request", (request) => {
    if (request.url().includes("/__cct/")) calls++;
  });
  await app.clock.runFor("10:00");
  await app.waitForTimeout(500);
  expect(calls).toBe(0);
});
