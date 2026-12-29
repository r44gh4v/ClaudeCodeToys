<!-- What is used seldom about hooks: the "..." menu of the page head, and its dialogs. -->
<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import Upload from "@lucide/svelte/icons/upload";
  import { toast } from "svelte-sonner";
  import { Button, CodeText, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Notice, RowMenu, type RowMenuItem } from "@/design-system";
  import { showHidden } from "@/lib/hidden";
  import { BackendError, type ConfigScope, type HooksImport, type JsonValue, type SettingsLayerInfo, backend } from "@/lib/ipc";
  import { saveTextFile } from "@/lib/native";
  import { changes } from "@/stores/changes.svelte";
  import { useEnvironments } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { type HookTemplate, hooksFor, platformOf, templatesFor } from "./templates";

  interface Props {
    projectRoot: string | null;
    scope: ConfigScope | "effective";
    /** The settings file being edited, when it can be changed. */
    target: SettingsLayerInfo | undefined;
    /** The level on screen has hooks to export. */
    canExport: boolean;
  }
  let { projectRoot, scope, target, canExport }: Props = $props();

  const environments = useEnvironments();
  const environment = $derived(environments.data?.find((item) => item.id === session.environment));
  const templates = $derived(environment ? templatesFor(platformOf(environment)) : []);

  const message = (error: unknown, fallback: string) => (error instanceof BackendError ? error.message : fallback);

  /** Adds hooks to the file being edited, after they have been reviewed. */
  async function add(hooks: JsonValue, summary: string, question: string): Promise<boolean> {
    if (!target) return false;
    try {
      const request = await backend.call("hooks_plan_add", { file: target.file, hooks });
      return await changes.apply(request, { feature: "hooks", summary, review: true, confirmLabel: "Add hook", question, under: summary });
    } catch (error) {
      toast.error(message(error, "The hooks could not be added."));
      return false;
    }
  }

  let choosing = $state(false);
  // A long command is cut to two lines until it is asked for in full.
  const LONG = 80;
  let whole = $state<Record<string, boolean>>({});
  async function useTemplate(template: HookTemplate) {
    if (await add(hooksFor(template), `Added the ready-made hook "${template.name}"`, "Let this hook run by itself?")) choosing = false;
  }

  async function exportHooks() {
    if (scope === "effective") return;
    try {
      const file = await backend.call("hooks_export", { environment: session.environment, projectRoot, scope });
      const outcome = await saveTextFile(file.name, file.text);
      if (outcome.kind === "cancelled") return;
      toast.success(outcome.kind === "saved" ? `Saved the hooks to ${outcome.path}` : `Downloaded ${file.name}`, {
        description: file.leftOut > 0 ? "Hooks that held a credential were left out." : undefined,
      });
    } catch (error) {
      toast.error(message(error, "The hooks could not be exported."));
    }
  }

  let fileInput = $state<HTMLInputElement | null>(null);
  let imported = $state<HooksImport | null>(null);
  async function importFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    try {
      imported = await backend.call("hooks_import", { text: await file.text() });
    } catch (error) {
      toast.error(message(error, "That file could not be read as hooks."));
    }
  }
  async function addImported() {
    if (imported && (await add(imported.hooks, "Added hooks from a file", "Let the imported hooks run by themselves?"))) imported = null;
  }

  const items = $derived<RowMenuItem[]>([
    ...(target
      ? [
          { label: "Ready-made hooks", icon: Sparkles, onselect: () => (choosing = true) },
          { label: "Import hooks", icon: Upload, onselect: () => fileInput?.click() },
        ]
      : []),
    ...(canExport && scope !== "effective" ? [{ label: "Export hooks", icon: Download, onselect: () => void exportHooks() }] : []),
  ]);
</script>

{#if items.length > 0}
  <RowMenu boxed label="More for hooks" {items} />
{/if}
{#if target}
  <input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Hooks file to import" onchange={importFile} />
{/if}

<Dialog bind:open={choosing}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-xl">
    <DialogHeader>
      <DialogTitle>Ready-made hooks</DialogTitle>
      <DialogDescription>Each runs the command shown, with your permissions. You see the whole change before it is saved.</DialogDescription>
    </DialogHeader>
    <ul class="flex min-h-0 flex-col gap-4 overflow-y-auto pr-1">
      {#each templates as template (template.id)}
        <li class="flex flex-col gap-1.5">
          <!-- "Add" stands beside the name, as in the other lists of things to add. -->
          <div class="flex items-center gap-3">
            <span class="text-fg min-w-0 flex-1 text-sm font-medium">{template.name}</span>
            <Button variant="outline" size="sm" disabled={changes.busy} aria-label={`Add: ${template.name}`} onclick={() => useTemplate(template)}>Add</Button>
          </div>
          <p class="text-fg-muted text-xs">{template.description} {template.needs}</p>
          {const long = $derived(template.command.length > LONG)}
          <div class="bg-sunken rounded-control px-3 py-2">
            <pre class={["m-0 text-xs break-all whitespace-pre-wrap", long && !whole[template.id] ? "line-clamp-2" : "block"]}><code class="text-fg">{template.command}</code></pre>
          </div>
          {#if long}
            <div>
              <Button variant="ghost" size="sm" class="-ml-3" aria-expanded={whole[template.id] ?? false} aria-label={`${whole[template.id] ? "Show less of" : "Show the whole command of"} ${template.name}`} onclick={() => (whole[template.id] = !whole[template.id])}>
                {whole[template.id] ? "Show less" : "Show the whole command"}
              </Button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    <DialogFooter><Button variant="outline" onclick={() => (choosing = false)}>Close</Button></DialogFooter>
  </DialogContent>
</Dialog>

<Dialog open={imported !== null} onOpenChange={(open) => !open && (imported = null)}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-xl">
    <DialogHeader>
      <DialogTitle>Import hooks</DialogTitle>
      <DialogDescription>A hook runs with your permissions. Only add hooks from someone you trust.</DialogDescription>
    </DialogHeader>
    <div class="flex min-h-0 flex-col gap-3 overflow-y-auto pr-1">
      {#each imported?.notes ?? [] as note (note)}<Notice tone="info">{note}</Notice>{/each}
      {#each imported?.entries ?? [] as entry, index (index)}
        <div class="flex flex-col gap-1">
          <span class="text-fg-muted text-xs">{showHidden(entry.event)}{entry.matcher ? ` when ${showHidden(entry.matcher)}` : ""}</span>
          <code class="bg-sunken rounded-control text-fg block px-3 py-2 text-xs break-all whitespace-pre-wrap">{showHidden(entry.shown)}</code>
          {#if entry.warning}<p class="text-danger-fg text-xs"><CodeText text={entry.warning} /></p>{/if}
        </div>
      {/each}
    </div>
    <DialogFooter>
      <Button variant="outline" onclick={() => (imported = null)}>Cancel</Button>
      <Button disabled={changes.busy} onclick={addImported}>Review and add</Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
