/**
 * With less movement asked for, by the system or on the app's Settings page, nothing moves
 * for longer than an instant: on a page, while something loads or runs, and
 * when a dialog, a menu or a list opens.
 */
import type { Page } from "@playwright/test";
import { type Backend, expect, openPage, test } from "./fixtures";
import { forms } from "./forms";
import { open, overlays } from "./overlays";
import { declared, goTo } from "./pages";

/** What is animating or easing for longer than an instant, or again and again. */
async function moving(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const found = new Set<string>();
    // A millisecond: what is left of an animation when movement is turned off is a hundredth of that.
    const instant = 0.001;
    const seconds = (list: string) => list.split(",").map((value) => Number.parseFloat(value) * (value.trim().endsWith("ms") ? 0.001 : 1));
    const name = (element: Element) => `${element.tagName.toLowerCase()} "${(element.getAttribute("aria-label") ?? element.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 40)}" (${String(element.getAttribute("class")).slice(0, 60)})`;
    for (const element of document.querySelectorAll("*")) {
      for (const part of [null, "::before", "::after"]) {
        const style = getComputedStyle(element, part);
        if (part && style.content === "none") continue;
        const durations = seconds(style.animationDuration);
        const counts = style.animationIterationCount.split(",").map((count) => count.trim());
        style.animationName.split(",").forEach((animation, index) => {
          const duration = durations[index % durations.length]!;
          const repeats = counts[index % counts.length] === "infinite" && duration > 0;
          if (animation.trim() !== "none" && (duration > instant || repeats)) found.add(`animates${repeats ? " for ever" : ""}: ${name(element)}${part ?? ""}, ${animation.trim()}`);
        });
        if (Math.max(...seconds(style.transitionDuration)) > instant) found.add(`eases: ${name(element)}${part ?? ""}, ${style.transitionProperty}`);
      }
    }
    // What a script animates, which the style rules cannot shorten.
    for (const animation of document.getAnimations()) {
      const end = animation.effect?.getComputedTiming().endTime;
      if (animation.playState === "running" && Number(end) > instant * 1000) found.add(`still running: ${animation.constructor.name} of ${String(end)} ms`);
    }
    return [...found];
  });
}

async function still(page: Page): Promise<void> {
  const found = await moving(page);
  expect(found, found.join("\n")).toEqual([]);
}

/** Holds a command back, so that what shows the wait stays on screen. */
async function hold(page: Page, command: string): Promise<void> {
  await page.route("**/__cct/call", (route) => ((route.request().postDataJSON() as { cmd: string }).cmd === command ? new Promise<void>(() => {}) : route.fallback()));
}

const ways = [
  {
    name: "the system asks for less motion",
    async ask(app: Page, _backend: Backend) {
      await app.emulateMedia({ reducedMotion: "reduce" });
    },
    async restore(_backend: Backend, _before: unknown) {},
  },
  {
    name: "the app's Settings asks for less movement",
    async ask(app: Page, backend: Backend) {
      await backend.call("prefs_set", { key: "appearance", value: { theme: "standard", mode: "light", density: "comfortable", face: "geist", motion: "reduced" } });
      await app.reload();
      await expect(app.locator("html")).toHaveAttribute("data-motion", "reduced");
    },
    async restore(backend: Backend, before: unknown) {
      await backend.call("prefs_set", { key: "appearance", value: before });
    },
  },
];

for (const way of ways) {
  test.describe(`when ${way.name}`, () => {
    let before: unknown = null;
    test.beforeEach(async ({ app, backend }) => {
      const saved = await backend.call<{ key: string; value: unknown }[]>("prefs_all");
      before = saved.find((entry) => entry.key === "appearance")?.value ?? null;
      await way.ask(app, backend);
    });
    test.afterEach(async ({ backend }) => {
      await way.restore(backend, before);
    });

    for (const { path: route, title } of declared) {
      test(`nothing moves on the ${title} page`, async ({ app, backend }) => {
        await goTo(app, backend, route, title);
        await still(app);
      });
    }

    for (const form of forms) {
      test(`nothing moves in ${form.name}`, async ({ app, backend }) => {
        try {
          await form.show(app, backend);
          await still(app);
        } finally {
          await form.restore?.(backend);
        }
      });
    }

    for (const overlay of overlays) {
      test(`nothing moves when ${overlay.name} opens`, async ({ app, backend }) => {
        try {
          await open(app, backend, overlay, "mouse");
          await still(app);
        } finally {
          await overlay.restore?.(app, backend);
        }
      });
    }

    test("nothing moves while a page loads", async ({ app }) => {
      await hold(app, "usage_summary");
      await openPage(app, "Usage");
      await expect(app.locator('main [aria-busy="true"]')).not.toHaveCount(0);
      await still(app);
    });

    test("nothing moves while a command runs, and the run can still be seen to be going", async ({ app, backend }) => {
      const running = overlays.find((overlay) => overlay.name === "a command that is running")!;
      try {
        const { opened } = await open(app, backend, running, "mouse");
        // With its turning icon still, the wait is told by the output and the way to cancel it.
        await expect(opened.getByRole("button", { name: "Cancel command" })).toBeVisible();
        await still(app);
      } finally {
        await running.restore?.(app, backend);
      }
    });

    test("following a link to a folded setting goes there at once", async ({ app }) => {
      await openPage(app, "Claude settings");
      await expect(app.locator('[data-setting="model"]')).toBeVisible();
      await expect(app.locator('[data-setting="diffTool"]')).toHaveCount(0);
      // Read in the frame the row first appears: a smooth scroll would hardly have started.
      const moved = await app.evaluate(async () => {
        window.location.hash = "#/settings?key=diffTool";
        const frame = () => new Promise((done) => requestAnimationFrame(done));
        let row: Element | null;
        while (!(row = document.querySelector('[data-setting="diffTool"]'))) await frame();
        const [box, body] = [row.getBoundingClientRect(), document.querySelector("[data-page-body]")!.getBoundingClientRect()];
        return { top: box.top - body.top, bottom: body.bottom - box.bottom };
      });
      expect(moved.top).toBeGreaterThanOrEqual(0);
      expect(moved.bottom).toBeGreaterThanOrEqual(0);
    });
  });
}

test("movement is seen where it is wanted", async ({ app }) => {
  await hold(app, "usage_summary");
  await openPage(app, "Usage");
  await expect(app.locator('main [aria-busy="true"]')).not.toHaveCount(0);
  expect(await moving(app)).toContainEqual(expect.stringMatching(/^animates for ever/));
});
