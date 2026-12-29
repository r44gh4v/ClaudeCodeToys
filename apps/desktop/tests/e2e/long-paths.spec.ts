/** A path too long for its line keeps its start and its end in view. */
import { expect, openPage, test } from "./fixtures";

const folder = `/home/me/.claude/projects/-work-clients-${"a-very-long-folder-name-".repeat(5)}website/memory`;

test("the folder auto memory is read from keeps its start and its end", async ({ app }) => {
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd !== "docs_list") return route.fallback();
    const reply = (await (await route.fetch()).json()) as { ok: { notes: string[] } };
    reply.ok.notes = [`Auto memory is read from ${folder}.`];
    await route.fulfill({ json: reply });
  });
  await openPage(app, "Instructions");
  const path = app.getByRole("main").getByTitle(folder, { exact: true });
  await expect(path).toBeVisible();

  // The first and last characters drawn, leaving out what only a screen reader gets.
  const ends = () =>
    path.evaluate((line) => {
      const texts: Text[] = [];
      const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const holder = node.parentElement as HTMLElement;
        if (node.textContent && !holder.closest(".sr-only, .invisible")) texts.push(node as Text);
      }
      const drawn = (node: Text, at: number) => {
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, at + 1);
        const letter = range.getBoundingClientRect();
        for (let holder = node.parentElement; holder; holder = holder.parentElement) {
          const box = holder.getBoundingClientRect();
          if (getComputedStyle(holder).overflowX === "hidden" && (letter.left < box.left - 1 || letter.right > box.right + 1)) return false;
          if (holder === line) break;
        }
        return true;
      };
      const first = texts[0] as Text;
      const last = texts.at(-1) as Text;
      return {
        start: drawn(first, 0) && first.data.startsWith("/home/"),
        end: drawn(last, last.length - 1) && last.data.endsWith("/memory"),
        shortened: texts.map((text) => text.data).join("").includes("…"),
      };
    });
  await expect.poll(ends).toEqual({ start: true, end: true, shortened: true });

  // Copying it gives the path, not the line as it was cut.
  const copied = await path.evaluate((line) => {
    const data = new DataTransfer();
    line.dispatchEvent(new ClipboardEvent("copy", { clipboardData: data, bubbles: true, cancelable: true }));
    return data.getData("text/plain");
  });
  expect(copied).toBe(folder);
});
