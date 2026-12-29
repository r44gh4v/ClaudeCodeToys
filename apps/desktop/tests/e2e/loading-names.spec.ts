/** A page that is still loading says so by name. */
import { expect, openPage, test } from "./fixtures";

test("the launch options are named while they load", async ({ app }) => {
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd !== "registry_get") return route.fallback();
    await held;
    await route.fallback();
  });
  await openPage(app, "Launch options");
  const loading = app.getByRole("main").getByRole("status", { name: "Loading launch options" });
  await expect(loading).toContainText("Reading the options of Claude Code");
  answer();
  await expect(loading).toHaveCount(0);
});
