/** The message about a saved change does not run ahead of the control beside it. */
import { expect, openPage, test, USER_SETTINGS, writeOutside } from "./fixtures";

test("a switch shows the new value by the time the app says it was saved", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await openPage(app, "Hooks");
  const run = app.getByRole("switch", { name: "Run hooks" });
  await expect(run).toBeChecked();

  // From here the settings take a while to read, as they do in WSL.
  let wait = 700;
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd !== "settings_overview") return route.fallback();
    await new Promise((resolve) => setTimeout(resolve, wait));
    await route.fallback();
  });
  try {
    await run.click();
    await expect(app.getByText("Turned all hooks off")).toBeVisible();
    expect(await run.isChecked()).toBe(false);

    // A very slow read does not keep the message back.
    wait = 30_000;
    await run.click();
    await expect(app.getByText("Turned hooks back on")).toBeVisible({ timeout: 5000 });
  } finally {
    await writeOutside(backend, USER_SETTINGS, before);
  }
});
