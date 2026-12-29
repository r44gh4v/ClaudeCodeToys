/** A plugin is found in a marketplace, installed for a project and removed there. */
import { USER_SETTINGS, chooseLevel, expect, openPage, openRowMenu, test } from "./fixtures";

test("browse, install for this project, then uninstall it there", async ({ app, backend }) => {
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: {}, advanced: false } });
  const projects = await backend.call<{ id: string; path: string }[]>("projects_list", { environment: "host" });
  const project = projects.find((item) => item.path === "/work/app");
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project?.id }, advanced: false } });
  await app.reload();
  await openPage(app, "Plugins");

  await app.getByRole("searchbox", { name: "Search marketplace plugins" }).fill("release notes");
  // What it brings and needs is in the details under its row.
  await app.getByRole("button", { name: "release-helper", exact: true }).click();
  const details = app.locator("[data-row-details]");
  await expect(details).toContainText("Also needs");
  await expect(details).toContainText("formatter");
  await expect(details).toContainText("Skills: draft-notes");
  await chooseLevel(app, "project");
  // Installing is asked first, and Cancel puts the focus back where it was.
  const offer = app.getByRole("button", { name: "Install release-helper" });
  await offer.click();
  const question = app.getByRole("alertdialog", { name: 'Install "release-helper"?' });
  await expect(question).toContainText("claude-plugins-official");
  await expect(question).toContainText("can run code on this computer");
  await expect(question).toContainText("Skills: draft-notes");
  await question.getByRole("button", { name: "Cancel" }).click();
  await expect(app.getByRole("alertdialog")).toHaveCount(0);
  await expect(app.getByRole("dialog")).toHaveCount(0);
  await expect(offer).toBeFocused();

  // The typed form asks too, and closing the run's window goes back to it.
  await app.getByRole("button", { name: "Install by name", exact: true }).click();
  const box = app.getByRole("textbox", { name: "Plugin to install" });
  await box.fill("release-helper@claude-plugins-official");
  await box.press("Enter");
  await expect(app.getByRole("alertdialog")).toContainText("everyone on this project (/work/app)");
  await app.keyboard.press("Escape");
  await expect(app.getByRole("alertdialog")).toHaveCount(0);
  await expect(box).toBeFocused();
  await box.press("Enter");
  await app.getByRole("alertdialog").getByRole("button", { name: "Install" }).click();

  const installing = app.getByRole("dialog");
  await expect(installing).toContainText("claude plugin install release-helper@claude-plugins-official -s project");
  await expect(installing.getByRole("log", { name: "Command output" })).toContainText("Installed release-helper");
  await installing.getByRole("button", { name: "Close" }).first().click();
  await expect(box).toBeFocused();
  await expect(box).toHaveValue("");
  // Who the copy is for is in the installed row's details, which stand first on the page.
  await app.getByRole("button", { name: "release-helper", exact: true }).first().click();
  await expect(app.getByRole("term").filter({ hasText: "Installed for" }).locator("+ dd")).toContainText("everyone on this project (/work/app)");

  await (await openRowMenu(app, "More for release-helper")).getByRole("menuitem", { name: "Uninstall" }).click();
  await app.getByRole("dialog").getByRole("button", { name: "Uninstall" }).click();
  const removing = app.getByRole("dialog", { name: "Uninstalling release-helper" });
  await expect(removing).toContainText("claude plugin uninstall release-helper@claude-plugins-official -s project");
  await removing.getByRole("button", { name: "Close" }).first().click();
  await expect(app.getByRole("button", { name: "Install release-helper" })).toBeVisible();
});

test("turning a plugin off for this project writes the project's settings only", async ({ app, backend }) => {
  const projects = await backend.call<{ id: string; path: string }[]>("projects_list", { environment: "host" });
  const project = projects.find((item) => item.path === "/work/app");
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project?.id }, advanced: false } });
  await app.reload();
  await openPage(app, "Plugins");
  const mine = await backend.file(USER_SETTINGS);
  const projectValue = async () => (JSON.parse(await backend.file("/work/app/.claude/settings.json")) as { enabledPlugins?: Record<string, boolean> }).enabledPlugins?.["formatter@claude-plugins-official"];

  await chooseLevel(app, "project");
  const toggle = app.getByRole("switch", { name: "Turn formatter on or off" });
  await toggle.click();
  await expect.poll(projectValue).toBe(false);
  expect(await backend.file(USER_SETTINGS)).toBe(mine);

  await expect(toggle).not.toBeChecked();
  // Turning one on lets its hooks and servers run, so that is asked, once.
  await toggle.click();
  const question = app.getByRole("dialog");
  await expect(question).toContainText("Switches on");
  expect(await projectValue()).toBe(false);
  await question.getByRole("button", { name: "Save change" }).click();
  await expect.poll(projectValue).toBe(true);
  await expect(app.getByRole("dialog")).toHaveCount(0);
  await expect(toggle).toBeChecked();
});

test("a menu that is open when the list above it arrives stays in reach", async ({ app }) => {
  let arrive = () => {};
  const arrived = new Promise<void>((resolve) => (arrive = resolve));
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd === "plugins_catalog") await arrived;
    await route.fallback();
  });
  await openPage(app, "Plugins");
  const menu = await openRowMenu(app, "More for the marketplace claude-plugins-official");
  arrive();
  await expect(app.getByRole("button", { name: "Install release-helper", includeHidden: true })).toBeAttached();
  const remove = menu.getByRole("menuitem", { name: "Remove" });
  await expect(remove).toBeInViewport({ ratio: 1 });
  await remove.click();
  await expect(app.getByRole("dialog", { name: /^Remove the marketplace/ })).toBeVisible();
});
