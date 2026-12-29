/** A project's name stands apart from the words around it, whatever it is called. */
import { expect, openPage, test } from "./fixtures";

test("the servers of a project called project are still headed readably", async ({ app, backend }) => {
  const path = "/work/app";
  // The sample data may hold this project already: it is left as it was found.
  const registered = await backend.call<{ path: string; name: string }[]>("projects_list", { environment: "host" });
  const before = registered.find((each) => each.path === path);
  const project = await backend.call<{ id: string }>("projects_add", { environment: "host", path, name: null });
  try {
    await backend.call("projects_update", { id: project.id, name: "project", touch: false });
    await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project.id }, advanced: false } });
    await app.reload();
    await openPage(app, "MCP servers");
    await expect(app.getByRole("main").getByRole("heading", { name: /^From the project "project" \d+$/ })).toBeVisible();
  } finally {
    if (before) await backend.call("projects_update", { id: project.id, name: before.name, touch: false });
    else await backend.call("projects_remove", { id: project.id });
  }
});
