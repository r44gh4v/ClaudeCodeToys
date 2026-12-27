/**
 * How this copy of the app was installed and how it is updated, as the About section on the
 * Appearance page tells it. The sample backend says it is a direct download (playwright.config.ts
 * starts it with `--channel direct`), which is what the Windows installer records. There is no
 * updater yet, so the page must send the reader to the releases page and never promise that
 * the app updates itself.
 */
import { expect, openPage, test } from "./fixtures";

interface AppInfo {
  install: { channel: string; label: string; updateNote: string; releasesUrl?: string | null };
}

test("see how this copy is updated, and open the releases page", async ({ app, backend }) => {
  const { install } = await backend.call<AppInfo>("app_info");
  expect(install.channel).toBe("direct");
  expect(install.releasesUrl).toMatch(/^https:\/\/\S+\/releases$/);

  await openPage(app, "Appearance");
  const about = app.locator("section").filter({ has: app.getByRole("heading", { name: "About", exact: true }) });
  await expect(about).toContainText("Installed from");
  await expect(about).toContainText(install.label);
  await expect(about).toContainText("does not update itself");
  await expect(about).toContainText("releases page");
  await expect(about).not.toContainText("can update itself");

  // The link goes through the backend, which hands it to the system's browser.
  const opened = app.waitForRequest((request) => request.url().endsWith("/__cct/call") && request.postDataJSON()?.cmd === "open_external");
  await about.getByRole("button", { name: "Releases page" }).click();
  const request = await opened;
  expect(request.postDataJSON().args).toEqual({ url: install.releasesUrl });
  expect(await (await request.response())?.json()).toEqual({ ok: null });
  await expect(app.getByText("The browser could not be opened.")).toHaveCount(0);
});
