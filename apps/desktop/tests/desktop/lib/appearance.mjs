// The light or dark of the app's window: chosen on its Settings page, and seen
// in the title bar and in the page.
import { system } from "./system.mjs";
import { until } from "./wait.mjs";

/** The title bar's light or dark, or null where the system does not say. */
export const titleBar = async (app) => system.theme((await app.mainWindow()).id);

export async function choose(app, name) {
  await app.ui.click(["radio", name]);
  await until(async () => (await app.ui.attribute("aria-checked", ["radio", name])) === "true", `the choice ${name}`);
}

/** Waits until the title bar and the page are both drawn so. */
export async function drawn(app, wanted) {
  await until(
    async () => (await titleBar(app)) === wanted && (await app.driver.evaluate(() => document.documentElement.dataset.mode)) === wanted,
    `a ${wanted} title bar and page`,
  );
}
