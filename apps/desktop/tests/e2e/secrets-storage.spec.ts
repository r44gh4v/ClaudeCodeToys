/**
 * Credentials with no shape that gives them away: in a new server's command
 * line, and in the forms for changing a hook or the status line.
 */
import { type Backend, USER_SETTINGS, chooseLevel, closeText, expect, openAsText, openPage, openRowMenu, test } from "./fixtures";

async function replace(backend: Backend, text: string): Promise<void> {
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: USER_SETTINGS });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: USER_SETTINGS }, baseRevision: state.revision, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
}

test("adding a server never shows its credentials in the run dialog", async ({ app }) => {
  await openPage(app, "MCP servers");
  await app.getByRole("main").getByRole("button", { name: "Add server" }).first().click();
  const form = app.getByRole("dialog");
  await form.getByRole("textbox", { name: "Name", exact: true }).fill("private");
  await form.getByRole("radio", { name: "You, everywhere" }).click();
  await form.getByRole("textbox", { name: "Program" }).fill("npx");
  await form.getByRole("textbox", { name: "Arguments, one per line" }).fill("server\n--api-key\n9f8a7b6c5d");
  await form.getByRole("button", { name: "Add server" }).click();
  // Said first: the key is an argument of the command that adds it.
  await form.getByRole("button", { name: "Add anyway" }).click();

  const run = app.getByRole("dialog", { name: "Adding private" });
  await expect(run).toContainText("claude mcp add-json private");
  await expect(run).toContainText("--api-key");
  await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");
});

test("the forms for a hook and the status line ask before showing a credential", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const settings = JSON.parse(original) as Record<string, unknown>;
  const command = 'curl -H "x-api-key: 9f8a7b6c5d" https://example.com/done'; // gitleaks:allow (made up)
  settings.hooks = { Stop: [{ hooks: [{ type: "command", command }] }] };
  settings.statusLine = { type: "command", command };
  await replace(backend, JSON.stringify(settings, null, 2));

  for (const [page, open] of [
    ["Hooks", "Change, duplicate or remove this Stop hook"],
    ["Status line", "Change"],
  ] as const) {
    await openPage(app, page);
    await app.getByRole("main").getByRole("button", { name: open, exact: true }).click();
    // A hook's actions are in its menu.
    if (page === "Hooks") await app.getByRole("menuitem", { name: "Change" }).click();
    const form = app.getByRole("dialog");
    await expect(form.getByTestId("hidden-credential")).toContainText("x-api-key:");
    await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");
    await expect(form.locator("textarea")).toHaveCount(0);

    await form.getByRole("button", { name: /Show and edit/ }).click();
    await expect(form.locator("textarea")).toHaveValue(command);
    await form.getByRole("button", { name: "Cancel" }).click();
  }

  // The review before saving and History show the file's own lines, where the
  // command's quotes are escaped.
  await openPage(app, "Status line");
  await app.getByRole("main").getByRole("button", { name: "Change", exact: true }).click();
  const form = app.getByRole("dialog");
  await form.getByRole("button", { name: /Show and edit/ }).click();
  await form.locator("textarea").fill(`${command}?v=2`);
  await form.getByRole("button", { name: /Save|Review/ }).click();
  const review = app.getByRole("dialog").filter({ hasText: "?v=2" });
  await expect(review.getByText("x-api-key:").first()).toBeVisible();
  await expect(review).not.toContainText("9f8a7b6c5d");
  await review.getByRole("button", { name: "Cancel" }).click();
  // Leaving the changed form asks first, and says nothing of what was typed.
  await app.keyboard.press("Escape");
  const question = app.getByRole("alertdialog");
  await expect(question).not.toContainText("9f8a7b6c5d");
  await question.getByRole("button", { name: /Discard/ }).click();
  await expect(app.getByRole("dialog")).toHaveCount(0);

  await replace(backend, original);
  await openPage(app, "History");
  await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
  await expect(app.locator("body")).toContainText("x-api-key:");
  await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");
});

test("the Settings and Permissions pages hide a credential typed inside a value", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const settings = JSON.parse(original) as Record<string, unknown>;
  const command = "./line.sh --password 9f8a7b6c5d"; // gitleaks:allow (made up)
  settings.statusLine = { type: "command", command };
  settings.permissions = { allow: ["Bash(deploy --password 9f8a7b6c5d)"] }; // gitleaks:allow (made up)
  await replace(backend, JSON.stringify(settings, null, 2));
  // Changed behind the app's back, so start from a fresh read.
  await app.reload();
  const main = app.getByRole("main");
  const row = main.locator('[data-setting="statusLine.command"]');
  const nowhere = async () => {
    await expect(main).not.toContainText("9f8a7b6c5d");
    const held = await app.evaluate(() => [...document.querySelectorAll("input, textarea, [title], [aria-label]")].map((node) => `${(node as HTMLInputElement).value ?? ""} ${node.getAttribute("title")} ${node.getAttribute("aria-label")} ${node.getAttribute("placeholder")}`).join("\n"));
    expect(held).not.toContain("9f8a7b6c5d");
  };

  await openPage(app, "Claude settings");
  await main.getByRole("searchbox", { name: "Filter settings" }).fill("statusLine.command");
  await expect(row).toContainText("••••••••");
  await nowhere();

  // The combined view hides it too, until asked.
  await chooseLevel(app, "effective");
  await expect(row).toContainText("••••••••");
  await nowhere();

  // The JSON view asks before showing the file.
  await chooseLevel(app, "user");
  await openAsText(app);
  await expect(main).toContainText("statusLine.command");
  await expect(main.getByRole("button", { name: "Show the file, including credentials" })).toBeVisible();
  await nowhere();
  await closeText(app);
  await main.getByRole("searchbox", { name: "Filter settings" }).fill("statusLine.command");

  // Asked for, the stored text is there, and editing saves what was typed.
  await row.getByRole("button", { name: /^Show / }).click();
  const field = row.getByRole("textbox");
  await expect(field).toHaveValue(command);
  await field.fill(`${command} --wide`);
  await field.press("Tab");
  // A command Claude Code runs by itself is confirmed first, with the password still hidden.
  const review = app.getByRole("dialog", { name: "Save this with less protection?" });
  await expect(review).toContainText("will run automatically");
  await expect(review).not.toContainText("9f8a7b6c5d");
  await review.getByRole("button", { name: "Save change" }).click();
  await expect.poll(async () => backend.file(USER_SETTINGS)).toContain(`${command} --wide`);

  await openPage(app, "Permissions");
  await expect(main).toContainText("••••••••");
  await nowhere();
  // Removing a hidden rule does not name it, in the message either.
  await (await openRowMenu(main, "Change, move or remove the hidden rule")).getByRole("menuitem", { name: "Remove" }).click();
  await expect(app.getByText("Removed an Allowed rule that holds a credential")).toBeVisible();
  await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");

  await replace(backend, JSON.stringify(settings, null, 2));
  await app.reload();
  await main.getByRole("button", { name: "Show the rule, including the credential" }).click();
  await expect(main).toContainText("Bash(deploy --password 9f8a7b6c5d)");

  await replace(backend, original);
});

test("showing a credential in the combined view holds for that project only", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const settings = JSON.parse(original) as Record<string, unknown>;
  settings.statusLine = { type: "command", command: "./line.sh --password 9f8a7b6c5d" }; // gitleaks:allow (made up)
  settings.permissions = { allow: ["Bash(deploy --password 9f8a7b6c5d)"] }; // gitleaks:allow (made up)
  await replace(backend, JSON.stringify(settings, null, 2));
  const website = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/website", name: "Website" });
  const [first] = await backend.call<{ id: string; name: string }[]>("projects_list", { environment: "host" }).then((all) => all.filter((item) => item.id !== website.id));
  if (!first) throw new Error("the sample backend has no project");
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: website.id }, advanced: false } });
  await app.reload();
  const main = app.getByRole("main");
  const switchTo = async (name: string) => {
    await app.getByRole("button", { name: /^Project:/ }).click();
    await app.getByRole("menuitem", { name: new RegExp(name) }).click();
  };

  for (const [page, show] of [
    ["Claude settings", /^Show .*, including the credential$/],
    ["Permissions", "Show the rule, including the credential"],
  ] as const) {
    await openPage(app, page);
    await chooseLevel(app, "effective");
    if (page === "Claude settings") await main.getByRole("searchbox", { name: "Filter settings" }).fill("statusLine.command");
    // Both projects have been looked at, so switching keeps the rows on screen.
    await expect(main).toContainText("••••••••");
    await switchTo(first.name);
    await expect(main).toContainText("••••••••");
    await main.getByRole("button", { name: show }).click();
    await expect(main).toContainText("9f8a7b6c5d");
    await switchTo("Website");
    await expect(main).toContainText("••••••••");
    await expect(main).not.toContainText("9f8a7b6c5d");
  }

  await backend.call("projects_remove", { id: website.id });
  await replace(backend, original);
});

test("a file is not opened as text without asking when its text holds a credential", async ({ app, backend }) => {
  const main = app.getByRole("main");
  const show = main.getByRole("button", { name: "Show the file, including credentials" });

  // Only under a key that is repeated further down: none of the file's settings gives it away.
  const original = await backend.file(USER_SETTINGS);
  await replace(backend, original.replace("{", '{\n  "note": "--password 9f8a7b6c5d",\n  "note": "",')); // gitleaks:allow (made up)
  await app.reload();
  await openPage(app, "Claude settings");
  await openAsText(app);
  await expect(show).toBeVisible();
  await expect(main.locator("textarea")).toHaveCount(0);
  await show.click();
  await expect(main.locator("textarea")).toHaveValue(/9f8a7b6c5d/);
  await replace(backend, original);

  const file = "/work/app/.mcp.json";
  const servers = await backend.file(file);
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: file });
  const text = JSON.stringify({ mcpServers: { private: { command: "npx", env: { API_KEY: "9f8a7b6c5d" } } } }, null, 2); // gitleaks:allow (made up)
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: file }, baseRevision: state.revision, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
  const [project] = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project?.id }, advanced: false } });
  await app.reload();
  await openPage(app, "MCP servers");
  await main.getByRole("button", { name: "Edit as text" }).click();
  await expect(show).toBeVisible();
  await expect(main.locator("textarea")).toHaveCount(0);
  await show.click();
  await expect(main.locator("textarea")).toHaveValue(/9f8a7b6c5d/);
  await expect(main.locator("textarea")).toBeFocused();

  const now = await backend.call<{ revision: string }>("config_read", { environment: "host", path: file });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: file }, baseRevision: now.revision, change: { kind: "replaceText", text: servers } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
});
