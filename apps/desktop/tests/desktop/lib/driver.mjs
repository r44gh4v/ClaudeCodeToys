// The two ways into the app's web view: the DevTools protocol on Windows
// (WebView2) and WebDriver on Linux (WebKitGTK). Both offer the same few
// operations, so the trials are written once.
import { spawn } from "node:child_process";

import { chromium } from "@playwright/test";

import { sleep, until } from "./wait.mjs";

export async function cdpDriver(port) {
  const browser = await until(() => chromium.connectOverCDP(`http://127.0.0.1:${port}`, { timeout: 3000 }), "the web view's debugging port", 30_000);
  const page = await until(() => browser.contexts()[0]?.pages()[0], "the app's page");
  // Playwright tells a page it attaches to that the computer is light. The trials
  // are to see the light or dark the web view itself has.
  await page.emulateMedia({ colorScheme: null });
  const errors = [];
  page.on("pageerror", (error) => errors.push(`pageerror: ${error.message}`));
  page.on("console", (message) => message.type() === "error" && errors.push(`console: ${message.text()}`));
  const session = await page.context().newCDPSession(page);
  const keys = { Space: " " };
  return {
    kind: "cdp",
    errors,
    evaluate: (fn, arg) => page.evaluate(fn, arg),
    click: (selector) => page.locator(selector).click({ timeout: 10_000 }),
    fill: (selector, text) => page.locator(selector).fill(text, { timeout: 10_000 }),
    press: (key) => page.keyboard.press(keys[key] ?? key),
    screenshot: (path) => page.screenshot({ path }),
    /** The page as at 200% zoom: half the room, twice the pixels. */
    zoom: (width, height) => session.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: false }),
    crash: () => void session.send("Page.crash").catch(() => {}),
    close: () => void browser.close().catch(() => {}),
  };
}

const KEYS = { Enter: "\uE007", Tab: "\uE004", Escape: "\uE00C", Shift: "\uE008", Control: "\uE009", Space: " " };

/**
 * WebKitWebDriver starts the app itself, so the environment the app runs in is
 * the driver's.
 */
export const startWebkitDriver = (env, port) => spawn("WebKitWebDriver", [`--port=${port}`], { env: { ...env, TAURI_AUTOMATION: "true", TAURI_WEBVIEW_AUTOMATION: "true" }, stdio: "inherit" });

export async function webkitDriver(app, driver, port) {
  const base = `http://127.0.0.1:${port}`;
  const send = async (method, path, body) => {
    const reply = await fetch(base + path, { method, body: body && JSON.stringify(body), headers: { "content-type": "application/json" }, signal: AbortSignal.timeout(30_000) });
    const { value } = await reply.json();
    if (!reply.ok) throw new Error(`${method} ${path}: ${value?.error} ${value?.message}`);
    return value;
  };
  await until(() => send("GET", "/status"), "WebKitWebDriver");
  const { sessionId } = await send("POST", "/session", { capabilities: { alwaysMatch: { "webkitgtk:browserOptions": { binary: app, args: [] } } } });
  const at = `/session/${sessionId}`;
  const element = async (selector) => Object.values(await send("POST", `${at}/element`, { using: "css selector", value: selector }))[0];
  const evaluate = (fn, arg) => send("POST", `${at}/execute/sync`, { script: `return (${fn}).apply(null, arguments);`, args: arg === undefined ? [] : [arg] });
  // Playwright brings an element into view before it acts on it. This driver
  // does not reliably scroll the page's own scrolling area, so it is done here.
  const reveal = (selector) => evaluate((wanted) => document.querySelector(wanted)?.scrollIntoView({ block: "center", inline: "nearest" }), selector);
  return {
    kind: "webdriver",
    errors: [],
    evaluate,
    async click(selector) {
      await reveal(selector);
      try {
        await send("POST", `${at}/element/${await element(selector)}/click`, {});
      } catch (error) {
        // A button that closes the window takes the session with it.
        if (!error.message.includes("Session terminated")) throw error;
      }
    },
    async fill(selector, text) {
      await reveal(selector);
      const id = await element(selector);
      await send("POST", `${at}/element/${id}/clear`, {});
      await send("POST", `${at}/element/${id}/value`, { text });
    },
    async press(chord) {
      const parts = chord.split("+").map((part) => KEYS[part] ?? part);
      const actions = [...parts.map((value) => ({ type: "keyDown", value })), ...[...parts].reverse().map((value) => ({ type: "keyUp", value }))];
      await send("POST", `${at}/actions`, { actions: [{ type: "key", id: "keys", actions }] });
      await sleep(50);
    },
    async screenshot(path) {
      const { writeFileSync } = await import("node:fs");
      writeFileSync(path, Buffer.from(await send("GET", `${at}/screenshot`), "base64"));
    },
    close: () => void driver.kill(),
  };
}
