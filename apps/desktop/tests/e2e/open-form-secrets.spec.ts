/**
 * Journeys for credentials in open forms: another program writes the file
 * while a form holds what it was opened with. What was hidden stays hidden,
 * what was shown stays shown, and the new version is not printed unmasked.
 */
import { type Page } from "@playwright/test";
import { type Backend, USER_SETTINGS, chooseLevel, closeText, comeBack, expect, openAsText, openCategory, openPage, test, writeOutside } from "./fixtures";

// Made up. None has a shape that gives it away: the flag before it does.
const FIRST = "./first.sh --password 9f8a7b6c5d"; // gitleaks:allow (made up)
const SECOND = "./second.sh --password 1a2b3c4d5e"; // gitleaks:allow (made up)
const THIRD = "./third.sh --password 6f7e8d9c0b"; // gitleaks:allow (made up)
const VALUES = ["9f8a7b6c5d", "1a2b3c4d5e", "6f7e8d9c0b"];

const settings = (more: object) => `${JSON.stringify(more, null, 2)}\n`;
const statusLine = (command: string) => settings({ statusLine: { type: "command", command } });
const hook = (command: string) => settings({ hooks: { PreToolUse: [{ hooks: [{ type: "command", command }] }] } });

/** Writes the settings behind the app's back and waits until it has read them again. */
async function changeOutside(app: Page, backend: Backend, text: string) {
  await writeOutside(backend, USER_SETTINGS, text);
  const read = app.waitForResponse((response) => response.url().includes("/__cct/call") && (response.request().postDataJSON() as { cmd: string }).cmd === "settings_overview");
  await comeBack(app);
  await read;
}

/** Neither the text of the page nor any box on it holds one of the made-up values. */
async function nowhere(app: Page, values: readonly string[] = VALUES) {
  const held = await app.evaluate(() => [document.body.textContent ?? "", ...[...document.querySelectorAll("input, textarea")].map((node) => (node as HTMLInputElement).value)].join("\n"));
  for (const value of values) expect(held).not.toContain(value);
}

test("the status line form stays masked when the file changes under it", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, statusLine(FIRST));
  await openPage(app, "Status line");
  await app.getByRole("main").getByRole("button", { name: "Change", exact: true }).click();
  // Its title follows the file, so the dialog is not looked for by name.
  const form = app.getByRole("dialog");
  const masked = form.getByTestId("hidden-credential");
  await expect(masked).toContainText("./first.sh");

  await changeOutside(app, backend, statusLine(SECOND));
  await expect(form.getByText("This changed on disk while you were editing")).toBeVisible();
  await expect(masked).toContainText("./first.sh");
  await expect(form.locator("textarea")).toHaveCount(0);
  await form.getByRole("button", { name: "Compare" }).click();
  await expect(form.getByLabel("The new version")).toContainText("./second.sh --password");
  await nowhere(app);

  await form.getByRole("button", { name: "Keep mine" }).click();
  await expect(masked).toContainText("./second.sh");
  await nowhere(app);

  // Asked for, the command is shown. A command taken from the new version is asked about anew.
  await form.getByRole("button", { name: /Show and edit/ }).click();
  await expect(form.locator("textarea")).toHaveValue(SECOND);
  await changeOutside(app, backend, statusLine(THIRD));
  // Nobody asked to see the newer one, so comparing does not print it.
  await form.getByRole("button", { name: "Compare" }).click();
  await expect(form.getByLabel("The new version")).toContainText("./third.sh --password");
  await nowhere(app, [VALUES[2] as string]);
  await form.getByRole("button", { name: "Keep mine" }).click();
  await expect(masked).toContainText("./third.sh");
  await expect(form.locator("textarea")).toHaveCount(0);
  await nowhere(app);

  // The line is taken away: what the form still holds stays hidden.
  await changeOutside(app, backend, settings({}));
  await expect(masked).toContainText("./third.sh");
  await form.getByRole("button", { name: "Keep mine" }).click();
  await expect(masked).toContainText("./third.sh");
  await nowhere(app);

  await changeOutside(app, backend, statusLine(FIRST));
  await form.getByRole("button", { name: "Use the new version" }).click();
  await expect(masked).toContainText("./first.sh");
  await nowhere(app);
  await form.getByRole("button", { name: "Cancel" }).click();
  await writeOutside(backend, USER_SETTINGS, before);
});

test("the hook form keeps what was known of its command when the file changes", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, hook("echo harmless"));
  await openPage(app, "Hooks");
  const change = async () => {
    await app.getByRole("button", { name: "Change, duplicate or remove this PreToolUse hook" }).click();
    await app.getByRole("menuitem", { name: "Change" }).click();
  };
  await change();
  const command = app.getByRole("dialog").getByRole("textbox", { name: "Command to run" });
  await expect(command).toHaveValue("echo harmless");

  await changeOutside(app, backend, hook("echo another"));
  const form = app.getByRole("dialog");
  await expect(form.getByText("This hook changed on disk while you were editing")).toBeVisible();
  await expect(command).toHaveValue("echo harmless");
  await form.getByRole("button", { name: "Add mine as a new hook" }).click();
  await expect(command).toHaveValue("echo harmless");
  await form.getByRole("button", { name: "Cancel" }).click();

  await changeOutside(app, backend, hook(FIRST));
  await expect(app.getByRole("main")).toContainText("./first.sh");
  await change();
  const masked = form.getByTestId("hidden-credential");
  await expect(masked).toContainText("./first.sh");
  await changeOutside(app, backend, hook("echo another"));
  await expect(form.getByText("This hook changed on disk while you were editing")).toBeVisible();
  await expect(masked).toContainText("./first.sh --password");
  await nowhere(app);
  await form.getByRole("button", { name: "Add mine as a new hook" }).click();
  await expect(masked).toContainText("./first.sh --password");
  await expect(form.locator("textarea")).toHaveCount(0);
  await nowhere(app);
  await form.getByRole("button", { name: "Cancel" }).click();
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a text editor cannot compare a new version that holds a credential before it is asked for", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, settings({ model: "opus" }));
  await openPage(app, "Claude settings");
  await openAsText(app);
  const main = app.getByRole("main");
  await main.getByRole("textbox", { name: /^Contents of/ }).fill("{}\n");

  await changeOutside(app, backend, statusLine(SECOND));
  await expect(main.getByRole("button", { name: "Show the file, including credentials" })).toBeVisible();
  await expect(main.getByRole("button", { name: "Compare" })).toHaveCount(0);
  await nowhere(app);
  await changeOutside(app, backend, settings({ model: "opus" }));
  await main.getByRole("button", { name: "Discard changes" }).click();
  await closeText(app);
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a JSON box cannot compare a new value that holds a credential before it is asked for", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, hook("echo harmless"));
  await openPage(app, "Claude settings");
  await chooseLevel(app, "user");
  await openCategory(app, "Hooks and automation");
  const row = app.locator('[data-setting="hooks"]');
  await row.getByRole("button", { expanded: false }).first().click();
  await row.getByRole("textbox", { name: /as JSON/ }).fill("{}");

  await changeOutside(app, backend, hook(SECOND));
  await expect(row.getByTestId("hidden-credential")).toBeVisible();
  await expect(row.getByRole("button", { name: "Compare" })).toHaveCount(0);
  await nowhere(app);

  // The box comes back with what was typed, to be thrown away.
  await changeOutside(app, backend, hook("echo harmless"));
  await row.getByRole("button", { name: "Discard", exact: true }).click();
  await writeOutside(backend, USER_SETTINGS, before);
});
