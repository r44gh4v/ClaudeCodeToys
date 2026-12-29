// "System" has to keep following the computer after another choice was made in
// the app. Trying that changes the light or dark of the signed-in account, so
// it runs only on GitHub's machines, which are thrown away afterwards.
import { choose, drawn } from "../lib/appearance.mjs";
import { launch, sandbox } from "../lib/app.mjs";
import { system } from "../lib/system.mjs";
import { trial } from "../lib/trial.mjs";

const allowed = process.env.GITHUB_ACTIONS === "true" && process.env.RUNNER_ENVIRONMENT === "github-hosted" && process.env.CCT_DESTRUCTIVE_TRIALS === "1";
if (!allowed) throw new Error("refusing to run: this trial changes the computer's light or dark and runs only on GitHub's machines (GITHUB_ACTIONS, RUNNER_ENVIRONMENT=github-hosted and CCT_DESTRUCTIVE_TRIALS=1)");

trial("\"System\" follows the computer again after another choice", { skip: process.platform !== "win32" && "only Windows is changed from a script here" }, async (t) => {
  const before = await system.setSystemTheme(true);
  t.after(() => system.setSystemTheme(before === null ? null : before === 1));
  const app = await launch(t, sandbox("system-theme"));
  await app.ui.open("Settings");
  const follows = async (when) => {
    await drawn(app, "light", when);
    await system.setSystemTheme(false);
    await drawn(app, "dark", `${when}, the computer set to dark`);
    await system.setSystemTheme(true);
    await drawn(app, "light", `${when}, the computer set back to light`);
  };
  // First before anything is chosen: a failure here is not the choice's doing.
  await follows("before any choice in the app");
  // Both ways round: the choice may differ from the computer or agree with it.
  for (const chosen of ["Dark", "Light"]) {
    await choose(app, chosen);
    await drawn(app, chosen.toLowerCase(), `with ${chosen} chosen`);
    await choose(app, "System");
    await follows(`"System" after ${chosen}`);
  }
});
