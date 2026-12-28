<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Upload from "@lucide/svelte/icons/upload";
  import { toast } from "svelte-sonner";
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Label, Notice, RowMenu, Segmented } from "@/design-system";
  import { showHidden } from "@/lib/hidden";
  import { BackendError, type JsonValue, type McpImport, type McpScope, backend } from "@/lib/ipc";
  import { saveTextFile } from "@/lib/native";
  import { levelName } from "@/components/levels";
  import { session } from "@/stores/session.svelte";

  interface Props {
    projectRoot: string | null;
    /** Adds one server the usual way. Resolves to what stands in its way. */
    add: (name: string, scope: McpScope, config: JsonValue) => Promise<{ problems: string[]; added: boolean }>;
  }
  let { projectRoot, add }: Props = $props();

  let scope = $state<McpScope>("user");
  const options = $derived(
    (["user", "project", "local"] as const).map((value) => ({
      value,
      label: levelName(value),
      disabled: value !== "user" && !projectRoot,
    })),
  );
  $effect(() => {
    if (!projectRoot && scope !== "user") scope = "user";
  });

  const message = (error: unknown, fallback: string) => (error instanceof BackendError ? error.message : fallback);

  let exporting = $state(false);
  async function exportServers() {
    try {
      const file = await backend.call("mcp_export", { environment: session.environment, projectRoot, scope });
      const outcome = await saveTextFile(file.name, file.text);
      if (outcome.kind === "cancelled") return;
      exporting = false;
      toast.success(outcome.kind === "saved" ? `Saved the servers to ${outcome.path}` : `Downloaded ${file.name}`, {
        description: file.leftOut > 0 ? "Credentials were replaced with references to environment variables." : undefined,
      });
    } catch (error) {
      toast.error(message(error, "The servers could not be exported."));
    }
  }

  let fileInput = $state<HTMLInputElement | null>(null);
  let imported = $state<McpImport | null>(null);
  let outcome = $state<Record<string, string>>({});
  async function importFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    try {
      imported = await backend.call("mcp_import", { text: await file.text() });
      outcome = {};
    } catch (error) {
      toast.error(message(error, "That file could not be read as a list of servers."));
    }
  }
  async function addOne(name: string, config: JsonValue) {
    try {
      const result = await add(name, scope, config);
      outcome[name] = result.added ? "Added" : result.problems.join(" ");
    } catch (error) {
      outcome[name] = message(error, "The server could not be added.");
    }
  }
</script>

<RowMenu
  boxed
  label="More for MCP servers"
  items={[
    { label: "Import", icon: Upload, onselect: () => fileInput?.click() },
    { label: "Export", icon: Download, onselect: () => (exporting = true) },
  ]}
/>
<input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Server file to import" onchange={importFile} />

<Dialog bind:open={exporting}>
  <DialogContent class="sm:max-w-lg">
    <DialogHeader>
      <DialogTitle>Export servers</DialogTitle>
      <DialogDescription>The file holds no credentials: each is written as a reference to an environment variable.</DialogDescription>
    </DialogHeader>
    <div class="flex flex-col gap-1.5">
      <Label>Which servers</Label>
      <Segmented label="Which servers" value={scope} {options} onchange={(next) => (scope = next)} class="flex-wrap" />
    </div>
    <DialogFooter>
      <Button variant="outline" onclick={() => (exporting = false)}>Cancel</Button>
      <Button onclick={exportServers}>Export servers</Button>
    </DialogFooter>
  </DialogContent>
</Dialog>

<Dialog open={imported !== null} onOpenChange={(open) => !open && (imported = null)}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-xl">
    <DialogHeader>
      <DialogTitle>Import servers</DialogTitle>
      <DialogDescription>A server can be a program that runs on this computer. Only add servers from someone you trust.</DialogDescription>
    </DialogHeader>
    <div class="flex min-h-0 flex-col gap-4 overflow-y-auto pr-1">
      <div class="flex flex-col gap-1.5">
        <Label>Add them for</Label>
        <Segmented label="Add them for" value={scope} {options} onchange={(next) => (scope = next)} class="flex-wrap" />
      </div>
      {#each imported?.notes ?? [] as note (note)}<Notice tone="info">{note}</Notice>{/each}
      {#each imported?.servers ?? [] as server (server.name)}
        <div class="flex flex-col gap-1.5">
          <div class="flex items-center gap-3">
            <span class="text-fg min-w-0 flex-1 text-sm font-medium">{showHidden(server.name)}</span>
            <Button variant="outline" size="sm" disabled={outcome[server.name] === "Added"} aria-label={`Add ${server.name}`} onclick={() => addOne(server.name, server.config)}>Add</Button>
          </div>
          <code class="bg-sunken rounded-control text-fg block px-3 py-2 text-xs break-all whitespace-pre-wrap">{showHidden(JSON.stringify(server.config))}</code>
          {#if outcome[server.name]}<p class="text-fg-muted text-xs" role="status">{outcome[server.name]}</p>{/if}
        </div>
      {/each}
    </div>
    <DialogFooter><Button variant="outline" onclick={() => (imported = null)}>Close</Button></DialogFooter>
  </DialogContent>
</Dialog>
