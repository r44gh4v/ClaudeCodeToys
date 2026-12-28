// Runs in the app's own page. Checks every page of the app with axe, in every theme and mode,
// with a project selected so that project-level views are covered. It starts the audit and
// returns at once; progress and the result are left on `window.__axeReport`.
//
// The dev server must be serving the app (it also serves axe from node_modules).
// A page is checked only once it is ready. One that is not ready in time is listed in
// `notReady` and left unchecked, so that a half-drawn page never passes for a clean one.
// See docs/testing/accessibility.md for how to run it and read the result.
(() => {
  const wait = (ms) => new Promise((done) => setTimeout(done, ms));
  const options = window.__axeOptions ?? {};
  const themes = options.themes ?? ["workshop", "toybox", "terminal", "contrast"];
  const modes = options.modes ?? ["light", "dark"];
  const readyLimit = options.readyLimit ?? 15_000;
  window.__axeReport = { done: false, progress: "starting", report: [], notReady: [] };

  // What keeps a page from being ready: something in it says that it is loading, or an
  // animation that has an end is still running.
  const unready = () => {
    if (document.querySelector('main [aria-busy="true"]')) return "something is still loading";
    const moving = document.getAnimations().some((animation) => animation.playState === "running" && animation.effect?.getComputedTiming().endTime !== Infinity);
    return moving ? "something is still moving" : null;
  };
  // Resolves once the page has been ready for a few looks in a row, because what was just
  // asked for may not have started yet. Resolves with what was in the way if it never is.
  const ready = async () => {
    const until = performance.now() + readyLimit;
    for (let calm = 0; calm < 4; ) {
      await wait(50);
      const why = unready();
      calm = why ? 0 : calm + 1;
      if (why && performance.now() > until) return why;
    }
    return null;
  };

  (async () => {
    if (!window.axe) {
      await new Promise((resolve, reject) => {
        const script = document.createElement("script");
        script.src = "/node_modules/axe-core/axe.min.js";
        script.onload = resolve;
        script.onerror = () => reject(new Error("axe did not load"));
        document.head.appendChild(script);
      });
    }

    // Close the first-run welcome if it is showing.
    [...document.querySelectorAll('[role="dialog"] button')].find((button) => button.textContent.trim() === "Look around")?.click();
    await ready();

    // Select the first project, so pages show their project and local views too.
    const projectButton = [...document.querySelectorAll("header button")].find((button) => button.textContent.includes("Project:"));
    let project = null;
    if (projectButton?.textContent.includes("No project")) {
      projectButton.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerType: "mouse" }));
      projectButton.click();
      await ready();
      const first = document.querySelector('[role="menu"] [role="menuitem"], [role="menu"] [role="menuitemradio"]');
      project = first?.textContent.trim().slice(0, 60) ?? null;
      first?.click();
      await ready();
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await ready();
    }
    window.__axeReport.project = [...document.querySelectorAll("header button")].find((button) => button.textContent.includes("Project:"))?.textContent.replace(/\s+/g, " ").trim() ?? project;

    const root = document.documentElement;
    const pages = options.pages ?? [...new Set([...document.querySelectorAll('nav[aria-label="Main"] a[href^="#/"]')].map((a) => a.getAttribute("href")))];
    for (const theme of themes) {
      for (const mode of modes) {
        root.dataset.theme = theme;
        root.dataset.mode = mode;
        const found = new Map();
        for (const href of pages) {
          window.__axeReport.progress = `${theme} ${mode} ${href}`;
          location.hash = href.slice(1);
          const why = await ready();
          if (why) {
            window.__axeReport.notReady.push(`${theme} ${mode} ${href}: ${why}`);
            continue;
          }
          const result = await window.axe.run(document, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] } });
          for (const violation of result.violations) {
            const entry = found.get(violation.id) ?? { id: violation.id, impact: violation.impact, help: violation.help, pages: {}, samples: [] };
            entry.pages[href] = violation.nodes.length;
            for (const node of violation.nodes.slice(0, 3)) {
              if (entry.samples.length < 6) {
                entry.samples.push({
                  page: href,
                  target: String(node.target[0]).slice(-90),
                  html: node.html.replace(/\s+/g, " ").slice(0, 120),
                  why: (node.any[0]?.message ?? node.failureSummary ?? "").slice(0, 150),
                });
              }
            }
            found.set(violation.id, entry);
          }
        }
        window.__axeReport.report.push({ theme, mode, pages: pages.length, violations: [...found.values()] });
      }
    }
    window.__axeReport.done = true;
  })().catch((error) => {
    window.__axeReport.error = String(error);
    window.__axeReport.done = true;
  });
  return "started";
})();
