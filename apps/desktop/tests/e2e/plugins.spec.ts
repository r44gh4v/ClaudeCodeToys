/** A plugin is found in a marketplace, installed for a project and removed there. */
import { expect, openPage, test } from "./fixtures";

test("browse, install for this project, then uninstall it there", async ({ app, backend }) => {
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: {}, advanced: false } });
  const projects = await backend.call<{ id: string; path: string }[]>("projects_list", { environment: "host" });
  const project = projects.find((item) => item.path === "/work/app");
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project?.id }, advanced: false } });
  await app.reload();
  await openPage(app, "Plugins");

  await app.getByRole("searchbox", { name: "Search marketplace plugins" }).fill("release notes");
  await expect(app.getByText("Also needs: formatter")).toBeVisible();
  await expect(app.getByText("Skills: draft-notes")).toBeVisible();
  await app.getByRole("radio", { name: "This project" }).click();
  await app.getByRole("button", { name: "Install release-helper" }).click();

  const installing = app.getByRole("dialog");
  await expect(installing).toContainText("claude plugin install release-helper@claude-plugins-official -s project");
  await expect(installing.getByRole("log", { name: "Command output" })).toContainText("Installed release-helper");
  await installing.getByRole("button", { name: "Close" }).first().click();
  await expect(app.getByText("Installed for everyone on this project (/work/app)")).toBeVisible();

  await app.getByRole("button", { name: "Uninstall release-helper" }).click();
  await app.getByRole("dialog").getByRole("button", { name: "Uninstall" }).click();
  const removing = app.getByRole("dialog", { name: "Uninstalling release-helper" });
  await expect(removing).toContainText("claude plugin uninstall release-helper@claude-plugins-official -s project");
  await removing.getByRole("button", { name: "Close" }).first().click();
  await expect(app.getByRole("button", { name: "Install release-helper" })).toBeVisible();
});
