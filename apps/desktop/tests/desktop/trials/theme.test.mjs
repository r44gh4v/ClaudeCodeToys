// The title bar is drawn by the system, so only a real window shows whether it
// takes the light or dark chosen in the app.
import { choose, drawn, titleBar } from "../lib/appearance.mjs";
import { launch, sandbox } from "../lib/app.mjs";
import { trial } from "../lib/trial.mjs";

const mac = process.platform === "darwin";

trial("the title bar takes the light or dark chosen in the app", { skip: mac && "no driver reaches this web view" }, async (t) => {
  const box = sandbox("theme");
  let app = await launch(t, box);
  const computer = await titleBar(app);
  if (computer === null) return t.skip("this system does not say how a window's title bar is drawn");
  await app.ui.open("Settings");
  await choose(app, "Dark");
  await drawn(app, "dark");
  await choose(app, "Light");
  await drawn(app, "light");
  await choose(app, "Dark");
  await drawn(app, "dark");

  // Kept: the next start is dark before anything is touched.
  await app.closeWindow();
  await app.exited();
  app = await launch(t, box);
  await drawn(app, "dark");

  await app.ui.open("Settings");
  await choose(app, "System");
  await drawn(app, computer);
  await app.shot("theme-system");
});
