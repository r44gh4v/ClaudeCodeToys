/** What search says while some of what it searches is still being read. */
import { expect, test } from "./fixtures";

test("search says what it is still reading, until it has read it", async ({ app }) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd === "mcp_list") await held;
    return route.fallback();
  });
  // Answers already fetched would be reused, so start afresh.
  await app.reload();
  await expect(app.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();

  await app.keyboard.press("Control+k");
  const reading = app.getByRole("dialog").getByRole("status").filter({ hasText: "Still reading" });
  await expect(reading).toContainText("MCP servers");
  release();
  await expect(reading).toHaveCount(0);
});
