<script lang="ts">
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Label, Notice, Select, SelectContent, SelectItem, SelectTrigger, Switch } from "@/design-system";
  import { BackendError, type McpCopyPlan, type McpScope, type McpServer, backend } from "@/lib/ipc";
  import { changes } from "@/stores/changes.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { runner } from "@/stores/runner.svelte";
  import { session } from "@/stores/session.svelte";
  import WhoFor from "./WhoFor.svelte";

  interface Props {
    server: McpServer | null;
    onclose: () => void;
  }
  let { server, onclose }: Props = $props();

  const projects = useProjects();
  const current = $derived(projects.data?.find((item) => item.id === session.projectId));

  let toScope = $state<McpScope>("user");
  let toProject = $state("");
  let move = $state(false);
  let problem = $state<string | null>(null);
  let working = $state(false);
  /** A plan that writes references, shown before anything is done. */
  let plan = $state<McpCopyPlan | null>(null);
  /** What has to be read before the copy is made. */
  let cautions = $state<string[]>([]);

  // A new server starts the form afresh.
  $effect.pre(() => {
    if (!server) return;
    toScope = server.scope === "user" && current ? "project" : "user";
    toProject = current?.path ?? projects.data?.[0]?.path ?? "";
    move = false;
    problem = null;
    plan = null;
    cautions = [];
  });
  // Another choice makes another plan.
  const choose = (next: () => void) => {
    next();
    plan = null;
    problem = null;
    cautions = [];
  };

  // The project is chosen in the box below, and the choices name it.
  const chosen = $derived(projects.data?.find((item) => item.path === toProject)?.name ?? null);

  async function submit() {
    const source = server;
    if (!source) return;
    const args = {
      environment: session.environment,
      projectRoot: current?.path ?? null,
      name: source.name,
      scope: source.scope,
      toScope,
      toProjectRoot: toScope === "user" ? null : toProject,
      removeSource: move,
    };
    working = true;
    problem = null;
    try {
      const next = await backend.call("mcp_plan_copy", args);
      if (next.references.length > 0 && !plan) {
        plan = next;
        return;
      }
      if (cautions.length === 0) {
        cautions = await backend.call("mcp_cautions", { kind: "copy", args });
        if (cautions.length > 0) return;
      }
      const verb = args.removeSource ? "Moved" : "Copied";
      const summary = `${verb} the MCP server "${source.name}"`;
      onclose();
      if (next.change) {
        if (!(await changes.apply(next.change, { feature: "mcp", summary, review: true, confirmLabel: args.removeSource ? "Move server" : "Copy server" }))) return;
        // A move from Claude Code's own records is finished by Claude Code.
        if (args.removeSource && !next.remove) {
          const ended = { succeeded: `Removed ${source.name}`, failed: `Could not remove ${source.name}` };
          await runner.run(`Removing ${source.name}`, ["mcp", "remove", source.name, "-s", source.scope], { cwd: args.projectRoot, ended });
        }
      } else {
        const [doing, ended] = args.removeSource
          ? ["Moving", { succeeded: `Moved ${source.name}`, failed: `Could not move ${source.name}` }]
          : ["Copying", { succeeded: `Copied ${source.name}`, failed: `Could not copy ${source.name}` }];
        const ran = await runner.start(`${doing} ${source.name}`, `claude mcp add-json ${source.name} …`, { cmd: "mcp_copy", args }, ended);
        if (!ran) return;
      }
      if (next.remove) await changes.apply(next.remove, { feature: "mcp", summary, review: true, confirmLabel: "Remove the original" });
    } catch (error) {
      problem = error instanceof BackendError ? error.message : "The server could not be copied.";
    } finally {
      working = false;
    }
  }
</script>

<Dialog open={server !== null} onOpenChange={(open) => !open && onclose()}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-lg">
    {#if server}
      <DialogHeader>
        <DialogTitle>Copy the server "{server.name}"</DialogTitle>
        <DialogDescription>Its values are copied for you and are never shown here.</DialogDescription>
      </DialogHeader>
      <div class="flex min-h-0 flex-col gap-4 overflow-y-auto pr-1">
        <WhoFor
          label="Who is the copy for"
          value={toScope === "managed" ? "user" : toScope}
          project={chosen}
          withoutProject={(projects.data?.length ?? 0) === 0}
          onchange={(level) => choose(() => (toScope = level))}
        />
        {#if toScope !== "user"}
          <div class="flex flex-col gap-1.5">
            <Label for="mcp-copy-project">Project</Label>
            <Select type="single" value={toProject} onValueChange={(next) => choose(() => (toProject = next))}>
              <SelectTrigger id="mcp-copy-project" class="w-full">{chosen ?? "Choose a project"}</SelectTrigger>
              <SelectContent class="max-h-72">
                {#each projects.data ?? [] as item (item.id)}<SelectItem value={item.path} label={item.name}>{item.name}</SelectItem>{/each}
              </SelectContent>
            </Select>
          </div>
        {/if}
        <div class="flex items-center gap-3">
          <Switch id="mcp-copy-move" bind:checked={() => move, (next) => choose(() => (move = next))} />
          <Label for="mcp-copy-move">Move it: remove it from where it is now</Label>
        </div>
        {#if plan}
          <Notice tone="warning" title="Set these in your environment">
            The shared file gets references in place of the values, so set these variables before using it: <code>{plan.references.join(", ")}</code>
          </Notice>
        {/if}
        {#each cautions as caution (caution)}<Notice tone="warning">{caution}</Notice>{/each}
        {#if problem}<Notice tone="warning">{problem}</Notice>{/if}
      </div>
      <DialogFooter>
        <Button variant="outline" onclick={onclose}>Cancel</Button>
        <Button disabled={working || changes.busy || runner.busy || (toScope !== "user" && !toProject)} onclick={submit}>{cautions.length > 0 ? "Continue anyway" : plan ? "Review and continue" : move ? "Move server" : "Copy server"}</Button>
      </DialogFooter>
    {/if}
  </DialogContent>
</Dialog>
