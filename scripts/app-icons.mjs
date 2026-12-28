// Makes every size of the app's icon from apps/desktop/app-icon.svg: `pnpm icons`.
// Run it after changing that file, and commit what it writes.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const desktop = join(import.meta.dirname, "..", "apps", "desktop");
const source = join(desktop, "app-icon.svg");
const icons = join(desktop, "src-tauri", "icons");
const cli = join(desktop, "node_modules", "@tauri-apps", "cli", "tauri.js");
const make = (from, to) => execFileSync(process.execPath, [cli, "icon", from, "--output", to], { cwd: desktop, stdio: ["ignore", "ignore", "inherit"] });

make(source, icons);
for (const phone of ["android", "ios"]) rmSync(join(icons, phone), { recursive: true, force: true });

// macOS icons leave an empty margin around the tile: 824 of 1024 are drawn on.
const temp = mkdtempSync(join(tmpdir(), "app-icon-"));
try {
  const svg = readFileSync(source, "utf8");
  const [, size] = /viewBox="0 0 (\d+) \1"/.exec(svg) ?? [];
  if (!size) throw new Error('app-icon.svg needs a square viewBox that starts at "0 0"');
  const whole = (Number(size) * 1024) / 824;
  const margin = (whole - Number(size)) / 2;
  const padded = join(temp, "icon.svg");
  writeFileSync(padded, svg.replace(/viewBox="[^"]+"/, `viewBox="${-margin} ${-margin} ${whole} ${whole}"`));
  make(padded, join(temp, "out"));
  copyFileSync(join(temp, "out", "icon.icns"), join(icons, "icon.icns"));
} finally {
  rmSync(temp, { recursive: true, force: true });
}
