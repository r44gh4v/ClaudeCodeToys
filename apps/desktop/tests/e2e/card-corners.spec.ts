/** A row's fill under the pointer stays inside the rounded card it stands in. */
import { expect, openPage, test } from "./fixtures";

test("the first and last server of a card are rounded like the card", async ({ app }) => {
  await openPage(app, "MCP servers");
  const rows = app.getByRole("main").locator('[data-testid^="mcp-server-"] > [data-row], [data-testid^="mcp-other-"] > [data-row]');
  await expect(rows.first()).toBeVisible();

  const square = await app.getByRole("main").evaluate((main) => {
    const found: string[] = [];
    for (const card of main.querySelectorAll("[data-rows]")) {
      const inCard = [...card.querySelectorAll("[data-row]")];
      for (const [row, edge] of [
        [inCard[0], "Top"],
        [inCard.at(-1), "Bottom"],
      ] as const) {
        if (!row) continue;
        const style = getComputedStyle(row);
        if (style[`border${edge}LeftRadius`] === "0px" || style[`border${edge}RightRadius`] === "0px") found.push(`${edge} of ${row.textContent?.trim().slice(0, 40)}`);
      }
    }
    return found;
  });
  expect(square).toEqual([]);
});
