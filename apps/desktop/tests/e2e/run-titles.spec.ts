/** Once a command has ended, its dialog says what happened, not what was being done. */
import type { Page } from "@playwright/test";
import { expect, openPage, test } from "./fixtures";

/** Answers the next command in place of Claude Code, which the sample data does not stand in for. */
async function ends(app: Page, success: boolean): Promise<void> {
  await app.unroute("**/__cct/stream");
  await app.route("**/__cct/stream", (route) => route.fulfill({ body: `${JSON.stringify({ type: "exit", code: success ? 0 : 1, success })}\n` }));
}

async function endsAs(app: Page, title: string): Promise<void> {
  const run = app.getByRole("dialog", { name: title, exact: true });
  await expect(run).toBeVisible();
  await run.getByRole("button", { name: "Close" }).first().click();
  await expect(run).toBeHidden();
}

test("adding, changing, moving and removing an MCP server each say how they ended", async ({ app }) => {
  await openPage(app, "MCP servers");
  const main = app.getByRole("main");
  const add = async () => {
    await main.getByRole("button", { name: "Add server" }).first().click();
    const form = app.getByRole("dialog");
    await form.getByRole("textbox", { name: "Name", exact: true }).fill("journey");
    await form.getByRole("radio", { name: "You, everywhere" }).click();
    await form.getByRole("textbox", { name: "Program" }).fill("npx");
    await form.getByRole("button", { name: "Add server" }).click();
  };

  await ends(app, false);
  await add();
  await endsAs(app, "Could not add journey");
  // The form opens again with what was typed, and is left.
  await app.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await ends(app, true);
  await add();
  await endsAs(app, "Added journey");

  await main.getByRole("button", { name: "notion", exact: true }).click();
  const change = async () => {
    await main.getByRole("button", { name: "Change notion", exact: true }).click();
    const form = app.getByRole("dialog", { name: 'Change the server "notion"' });
    await form.getByRole("textbox", { name: "Address" }).fill("https://mcp.example.com/other");
    await form.getByRole("button", { name: "Save changes" }).click();
  };
  await change();
  await endsAs(app, "Changed notion");
  await ends(app, false);
  await change();
  await endsAs(app, "Could not change notion");
  await app.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();

  const remove = async () => {
    await main.getByRole("button", { name: "Remove notion", exact: true }).click();
    await app.getByRole("dialog").getByRole("button", { name: "Remove", exact: true }).click();
  };
  await remove();
  await endsAs(app, "Could not remove notion");
  await ends(app, true);
  await remove();
  await endsAs(app, "Removed notion");

  for (const [move, ended, success] of [
    [false, "Copied notion", true],
    [true, "Could not move notion", false],
  ] as const) {
    await ends(app, success);
    await main.getByRole("button", { name: "Copy or move notion", exact: true }).click();
    const form = app.getByRole("dialog", { name: 'Copy the server "notion"' });
    // Kept by Claude Code for one project, so the command makes the copy.
    await form.getByRole("radio").nth(2).click();
    if (move) await form.getByRole("switch", { name: "Move it: remove it from where it is now" }).click();
    await form.getByRole("button", { name: move ? "Move server" : "Copy server" }).click();
    await endsAs(app, ended);
  }
});
