/**
 * What single pages promise beyond the main journeys: the controls on them
 * that nothing else presses.
 */
import { type Page } from "@playwright/test";
import {
  SAMPLE_SECRET,
  USER_SETTINGS,
  chooseLevel,
  comeBack,
  expect,
  failing,
  modelControl,
  openPage,
  openRowMenu,
  test,
  writeOutside,
} from "./fixtures";

const main = (page: Page) => page.getByRole("main");

/** Chooses from the "..." menu of a permission rule's row. */
const ruleAction = async (page: Page, rule: string, action: "Change" | "Remove") =>
  (await openRowMenu(page, `Change, move or remove ${rule}`)).getByRole("menuitem", { name: action, exact: true }).click();

/** Answers one command with the backend's own answer, changed, for states the sample cannot hold. */
async function answering<T>(page: Page, command: string, change: (ok: T) => void) {
  await page.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd !== command) return route.fallback();
    const response = await route.fetch();
    const reply = (await response.json()) as { ok: T };
    change(reply.ok);
    return route.fulfill({ response, json: reply });
  });
  // Answers already fetched would be reused, so start afresh.
  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
}

test("Usage shows the period chosen, as a chart or a table, and the chart follows the arrow keys", async ({ app }) => {
  await openPage(app, "Usage");
  const chart = app.getByRole("group", { name: /^Tokens per day/ });
  await expect(chart.getByRole("button")).toHaveCount(30);
  await app.getByRole("radio", { name: "7 days" }).click();
  await expect(chart.getByRole("button")).toHaveCount(7);
  await expect(main(app)).toContainText("Whole sessions are counted, so this can include spending from before the period.");

  await chart.getByRole("button").first().focus();
  await app.keyboard.press("ArrowRight");
  await expect(chart.getByRole("button").nth(1)).toBeFocused();
  await expect(chart.getByRole("status")).toContainText("Responses");

  await app.getByRole("button", { name: "Show as table" }).click();
  await expect(main(app).getByRole("row")).toHaveCount(8);
  await app.getByRole("button", { name: "Show as chart" }).click();
  await expect(chart).toBeVisible();
});

test("Settings lists keys it does not know, and says so when the file changed under it", async ({ app, backend }) => {
  await openPage(app, "Claude settings");
  await expect(main(app)).toContainText("someFutureSetting");

  const fastMode = app.getByRole("switch", { name: "Fast mode", exact: true });
  await expect(fastMode).not.toBeChecked();
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, before.replace('"model": "opus"', '"model": "sonnet"'));
  await fastMode.click();
  await expect(app.getByText("The file changed on disk")).toBeVisible();
  // Nothing of the outside change is lost, and the refused one is not written.
  expect(await backend.file(USER_SETTINGS)).not.toContain("fastMode");
  await expect(modelControl(app)).toHaveText("Sonnet");
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a link to a setting marks it, and \"Only what is set\" leaves the rest out", async ({ app }) => {
  await openPage(app, "Claude settings");
  const unset = app.getByRole("switch", { name: "Fast mode", exact: true });
  await expect(unset).toBeVisible();
  await app.getByRole("switch", { name: "Only what is set" }).click();
  await expect(unset).toHaveCount(0);
  await expect(modelControl(app)).toBeVisible();

  await app.goto("/#/settings?key=model");
  await expect(app.locator('[data-setting="model"]')).toBeInViewport();
});

test("a rule is removed on its own, and the combined view names where each comes from", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await openPage(app, "Permissions");
  await ruleAction(app, "Bash(git status)", "Remove");
  await expect.poll(() => backend.file(USER_SETTINGS)).not.toContain('"Bash(git status)"');
  const rules = (text: string) => (JSON.parse(text) as { permissions: unknown }).permissions;
  const expected = JSON.parse(before) as { permissions: { allow: string[] } };
  expected.permissions.allow = expected.permissions.allow.filter((rule) => rule !== "Bash(git status)");
  expect(rules(await backend.file(USER_SETTINGS))).toEqual(expected.permissions);
  await writeOutside(backend, USER_SETTINGS, before);

  await chooseLevel(app, "effective");
  const rule = main(app).getByText("Bash(npm run *)", { exact: true });
  await expect(rule).toHaveCount(1);
  await expect(rule.locator("..")).toContainText("From you, in every project");
  // The combined view is for reading: a rule is changed in the file that holds it.
  await expect(app.getByRole("button", { name: /^Change, move or remove / })).toHaveCount(0);
});

test("a rule is changed where it stands, or moved to another list with the change shown first", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  type Lists = { permissions: { deny: string[]; allow: string[] } };
  const lists = async () => (JSON.parse(await backend.file(USER_SETTINGS)) as Lists).permissions;
  // Other journeys share this sample, so what was there is read, not assumed.
  const start = (JSON.parse(before) as Lists).permissions;
  const dialog = app.getByRole("dialog", { name: "Change a rule" });
  const box = dialog.getByRole("textbox", { name: "Rule" });
  const save = dialog.getByRole("button", { name: "Save change" });
  await openPage(app, "Permissions");

  // New text in the same list: nothing else in the file moves.
  await ruleAction(app, "Bash(git status)", "Change");
  await expect(box).toHaveValue("Bash(git status)");
  await expect(save).toBeDisabled();
  // The whole button is on screen: nothing around it cuts it off.
  await expect(save).toBeInViewport({ ratio: 1 });
  await box.fill("Bash(git diff)");
  await save.click();
  await expect(dialog).toHaveCount(0);
  await expect.poll(() => backend.file(USER_SETTINGS)).toBe(before.replace('"Bash(git status)"', '"Bash(git diff)"'));

  // Allowed to blocked only tightens, so it is saved at once.
  await ruleAction(app, "Bash(git diff)", "Change");
  await dialog.getByRole("radio", { name: "Block" }).click();
  await save.click();
  await expect(dialog).toHaveCount(0);
  await expect.poll(async () => (await lists()).deny).toEqual([...start.deny, "Bash(git diff)"]);
  expect((await lists()).allow).toEqual(start.allow.filter((rule) => rule !== "Bash(git status)"));

  // Blocked to asked loosens: the whole change is shown, and refusing it writes nothing.
  const tightened = await backend.file(USER_SETTINGS);
  await ruleAction(app, "Read(./.env)", "Change");
  await dialog.getByRole("radio", { name: "Ask" }).click();
  await save.click();
  const review = app.getByRole("dialog", { name: "Stop blocking this?" });
  await expect(review).toContainText("lifts the block");
  await review.getByRole("button", { name: "Cancel" }).click();
  await expect(review).toHaveCount(0);
  expect(await backend.file(USER_SETTINGS)).toBe(tightened);

  // A rule that is in the list already is said to be.
  await dialog.getByRole("radio", { name: "Block" }).click();
  await box.fill("Read(./secrets/**)");
  await expect(dialog.getByText("That rule is already there")).toBeVisible();
  await expect(save).toBeDisabled();

  // The file changes underneath: nothing is written, and the dialog says why.
  const outside = tightened.replace('"Read(./.env)",', '"Read(./other)",\n      "Read(./.env)",');
  await writeOutside(backend, USER_SETTINGS, outside);
  await box.fill("Read(./.env.local)");
  await save.click();
  await expect(dialog.getByText("This file changed since you opened the rule")).toBeVisible();
  await expect(save).toBeDisabled();
  expect(await backend.file(USER_SETTINGS)).toBe(outside);
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await writeOutside(backend, USER_SETTINGS, before);
});

test("an exception rule is explained, keeps its place, and a rule written twice is removed once", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  const deny = ["Read(*.env)", "Read(!sample.env)", "Read(*.env)"];
  await writeOutside(backend, USER_SETTINGS, JSON.stringify({ permissions: { deny } }, null, 2));
  const blocked = async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { permissions: { deny: string[] } }).permissions.deny;
  await openPage(app, "Permissions");

  await expect(main(app)).toContainText("An exception: the rules above it in this list");
  await expect(app.getByRole("button", { name: "Change, move or remove Read(*.env)" })).toHaveCount(2);

  // Without the second copy the exception reaches the block, so it is asked about.
  await app.getByRole("button", { name: "Change, move or remove Read(*.env)" }).last().click();
  await app.getByRole("menuitem", { name: "Remove" }).click();
  const review = app.getByRole("dialog", { name: "Stop blocking this?" });
  await expect(review).toContainText("is an exception");
  await review.getByRole("button", { name: "Stop blocking" }).click();
  await expect.poll(blocked).toEqual(["Read(*.env)", "Read(!sample.env)"]);
  // The file is written before the page has read it again.
  await expect(app.getByRole("button", { name: "Change, move or remove Read(*.env)" })).toHaveCount(1);

  await ruleAction(app, "Read(*.env)", "Change");
  const dialog = app.getByRole("dialog", { name: "Change a rule" });
  await dialog.getByRole("textbox", { name: "Rule" }).fill("Read(*.pem)");
  await dialog.getByRole("button", { name: "Save change" }).click();
  // New text for a block lifts the old one, so it is shown first.
  const changing = app.getByRole("dialog", { name: "Change what is blocked?" });
  await expect(changing).toContainText("lifts the block");
  await changing.getByRole("button", { name: "Change the block" }).click();
  await expect.poll(blocked).toEqual(["Read(*.pem)", "Read(!sample.env)"]);
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a rule that holds a credential is moved without ever being filled in masked", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  const rule = "Bash(deploy --password 9f8a7b6c5d)"; // gitleaks:allow (made up)
  await writeOutside(backend, USER_SETTINGS, JSON.stringify({ permissions: { allow: [rule] } }, null, 2));
  await openPage(app, "Permissions");

  await ruleAction(app, "the hidden rule", "Change");
  const dialog = app.getByRole("dialog", { name: "Change a rule" });
  await expect(dialog.getByRole("textbox", { name: "Rule" })).toHaveValue("");
  await expect(dialog).not.toContainText("9f8a7b6c5d");
  await dialog.getByRole("radio", { name: "Block" }).click();
  await dialog.getByRole("button", { name: "Save change" }).click();
  await expect(dialog).toHaveCount(0);
  await expect.poll(async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { permissions: { deny?: string[] } }).permissions.deny).toEqual([rule]);

  // Asked to be shown, it is filled in, and still not named in what is said about the change.
  await writeOutside(backend, USER_SETTINGS, JSON.stringify({ permissions: { allow: [rule] } }, null, 2));
  await comeBack(app);
  await expect(main(app)).toContainText("Nothing is blocked at this level");
  await app.getByRole("button", { name: "Show the rule, including the credential" }).click();
  await ruleAction(app, rule, "Change");
  await expect(dialog.getByRole("textbox", { name: "Rule" })).toHaveValue(rule);
  await dialog.getByRole("radio", { name: "Block" }).click();
  await dialog.getByRole("button", { name: "Save change" }).click();
  await expect(dialog).toHaveCount(0);
  const messages = app.locator("[data-sonner-toaster]");
  await expect(messages).toContainText("Changed an Allowed rule that holds a credential");
  await expect(messages).not.toContainText("9f8a7b6c5d");
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a sandbox that is on without its programs is said not to run, on the page and in Diagnostics", async ({ app }) => {
  // The sample's WSL distribution has the sandbox on and neither program.
  await app.getByRole("button", { name: /^Environment:/ }).click();
  await app.getByRole("menuitem", { name: /Ubuntu/ }).click();
  await openPage(app, "Permissions");
  // The limits of the fence, which it has by default, are said where it is switched on.
  await expect(main(app)).toContainText("It limits writing, not reading");
  await expect(main(app)).toContainText("The sandbox is turned on, but cannot run");
  await expect(main(app)).toContainText("bubblewrap and socat");
  await openPage(app, "Diagnostics");
  await expect(main(app)).toContainText("The sandbox is turned on, but cannot run");
});

test("the Run hooks switch turns every hook off and back on", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await openPage(app, "Hooks");
  const run = app.getByRole("switch", { name: "Run hooks" });
  await run.click();
  await expect.poll(() => backend.file(USER_SETTINGS)).toContain('"disableAllHooks": true');
  await expect(app.getByText("Hooks are turned off")).toBeVisible();
  await run.click();
  await expect.poll(() => backend.file(USER_SETTINGS)).not.toContain("disableAllHooks");
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a hook under a misspelled event is marked, and one the form cannot hold is not offered for editing", async ({ app }) => {
  type Overview = { layers: { file: { path: string }; value: Record<string, unknown> }[] };
  await answering<Overview>(app, "settings_overview", (overview) => {
    const user = overview.layers.find((layer) => layer.file.path === USER_SETTINGS)!;
    user.value.hooks = { PostToolUsed: [{ hooks: [{ type: "agent", prompt: "Check the work" }] }] };
  });
  await openPage(app, "Hooks");
  await expect(main(app)).toContainText("Unknown event");
  const menu = await openRowMenu(app, "Change, duplicate or remove this PostToolUsed hook");
  await expect(menu.getByRole("menuitem", { name: "Remove" })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: "Change" })).toHaveCount(0);
});

test("a field changed in an agent's form changes that line of the file only", async ({ app, backend }) => {
  const path = "/home/me/.claude/agents/test-writer.md";
  const before = await backend.file(path);
  await openPage(app, "Agents");
  await app.getByRole("navigation", { name: "Agents" }).getByRole("button").filter({ hasText: "test-writer" }).click();
  const description = app.getByRole("textbox", { name: /^Description/ });
  await description.fill("Writes tests that fail first");
  await description.blur();
  await app.getByRole("button", { name: "Save", exact: true }).click();
  await expect.poll(() => backend.file(path)).toBe(before.replace("Writes focused unit tests for changed code", "Writes tests that fail first"));
  await writeOutside(backend, path, before);
});

test("an instruction file is opened and saved from its page", async ({ app, backend }) => {
  const path = "/home/me/.claude/CLAUDE.md";
  const before = await backend.file(path);
  await openPage(app, "Instructions");
  await app.getByRole("navigation", { name: "Instructions" }).getByRole("button", { name: /CLAUDE\.md|Prefer small commits|My rules|User/ }).first().click();
  const box = app.getByRole("textbox", { name: "Contents" });
  await box.fill(`${before}- One more rule.\n`);
  await app.getByRole("button", { name: "Save", exact: true }).click();
  await expect.poll(() => backend.file(path)).toBe(`${before}- One more rule.\n`);
  await writeOutside(backend, path, before);
});

test("Copy report puts every finding on the clipboard, without credentials", async ({ app, backend, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await openPage(app, "Diagnostics");
  await expect(app.getByRole("button", { name: "What was checked" })).toBeVisible();
  const report = await backend.call<{ findings: { title: string }[] }>("diagnostics_run", { environment: "host", projectRoot: null });
  expect(report.findings.length).toBeGreaterThan(0);
  await app.getByRole("button", { name: "Copy report" }).click();
  const copied = () => app.evaluate(() => navigator.clipboard.readText());
  for (const finding of report.findings) await expect.poll(copied).toContain(finding.title);
  expect(await copied()).not.toContain(SAMPLE_SECRET);
});

test("a profile is made from the current settings, duplicated, renamed and deleted", async ({ app, backend }) => {
  const saved = async () => (await backend.call<{ owner: string; name: string; id: string }[]>("profiles_list")).filter((profile) => profile.owner === "user");
  const before = await saved();
  await openPage(app, "Profiles");

  await app.getByRole("button", { name: "From current settings" }).click();
  await app.getByRole("textbox", { name: "Name" }).fill("My setup");
  await app.getByRole("radio", { name: "JSON" }).click();
  await expect(app.getByRole("textbox", { name: "Settings", exact: true })).not.toHaveValue(new RegExp(SAMPLE_SECRET));
  await app.getByRole("button", { name: "Save profile" }).click();

  await (await openRowMenu(app, "More for My setup")).getByRole("menuitem", { name: "Duplicate" }).click();
  await app.getByRole("textbox", { name: "Name" }).fill("My second setup");
  await app.getByRole("button", { name: "Save profile" }).click();
  await expect.poll(async () => (await saved()).map((profile) => profile.name).sort()).toEqual([...before.map((profile) => profile.name), "My second setup", "My setup"].sort());

  await app.getByRole("button", { name: "Edit", exact: true }).click();
  await app.getByRole("textbox", { name: "Name" }).fill("My other setup");
  await app.getByRole("button", { name: "Save profile" }).click();
  await expect.poll(async () => (await saved()).some((profile) => profile.name === "My other setup")).toBe(true);

  for (const profile of await saved()) {
    if (!before.some((old) => old.id === profile.id)) await backend.call("profiles_delete", { id: profile.id });
  }
});

test("a project is added by its path, made a favourite, used and shown in the file manager", async ({ app, backend }) => {
  const list = () => backend.call<{ id: string; path: string; favorite: boolean }[]>("projects_list", { environment: "host" });
  await openPage(app, "Projects");
  await app.getByRole("textbox", { name: "Project folder path" }).fill("/work/website");
  await app.getByRole("button", { name: "Add", exact: true }).and(app.locator('[type="submit"]')).click();
  await expect.poll(async () => (await list()).map((project) => project.path)).toContain("/work/website");

  const favourite = async () => (await list()).find((project) => project.path === "/work/website")?.favorite;
  await (await openRowMenu(app, "More for website")).getByRole("menuitem", { name: "Add to favourites" }).click();
  await expect.poll(favourite).toBe(true);
  // The row says so, and the menu offers to take it back.
  await expect(app.getByRole("main").getByText("Favourite", { exact: true })).toBeVisible();
  await expect((await openRowMenu(app, "More for website")).getByRole("menuitem", { name: "Remove from favourites" })).toBeVisible();
  await app.keyboard.press("Escape");
  await app.getByRole("button", { name: "Use", exact: true }).first().click();
  await expect(app.getByRole("button", { name: /^Project:/ })).not.toContainText("No project");
  await (await openRowMenu(app, "More for website")).getByRole("menuitem", { name: "Show in the file manager" }).click();
  await expect(app.getByText("The folder could not be opened.")).toHaveCount(0);

  await backend.call("projects_remove", { id: (await list()).find((project) => project.path === "/work/website")!.id });
});

test("search says what it could not read, and reads it again when asked", async ({ app }) => {
  await failing(app, "mcp_list");
  // Search would take the answer of a read the Overview still has running, so start afresh.
  await app.reload();
  await expect(app.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
  await app.keyboard.press("Control+k");
  const search = app.getByRole("dialog");
  const retry = search.getByRole("option", { name: /MCP servers could not be read/ });
  await expect(retry).toBeVisible();
  await app.unroute("**/__cct/call");
  await retry.click();
  await expect(retry).toHaveCount(0);
});
