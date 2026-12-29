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

  // What a copy of each selection puts on the clipboard in place of the selection:
  // nothing where the browser's own copy is left alone.
  const copied = (what: "the whole line" | "across the cut" | "a part of the end" | "on into other text") =>
    path.evaluate((line, what) => {
      const drawn = line.querySelector("span[aria-hidden]:not(.invisible)")?.firstChild as Text;
      const cut = drawn.data.indexOf("…");
      const range = document.createRange();
      range.setStart(drawn, what === "a part of the end" ? drawn.length - "memory".length : Math.max(0, cut - 3));
      range.setEnd(drawn, what === "across the cut" ? cut + 4 : drawn.length);
      if (what === "the whole line") range.selectNodeContents(line);
      const other = document.createTextNode("other text");
      if (what === "on into other text") {
        line.after(other);
        range.setEnd(other, "other".length);
      }
      getSelection()?.removeAllRanges();
      getSelection()?.addRange(range);
      const data = new DataTransfer();
      line.dispatchEvent(new ClipboardEvent("copy", { clipboardData: data, bubbles: true, cancelable: true }));
      other.remove();
      return data.getData("text/plain");
    }, what);
  // Copying across the cut gives the path, not the line as it was cut.
  expect(await copied("the whole line")).toBe(folder);
  expect(await copied("across the cut")).toBe(folder);
  expect(await copied("a part of the end")).toBe("");
  expect(await copied("on into other text")).toBe("");
});
