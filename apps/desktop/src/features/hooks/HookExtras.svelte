<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Upload from "@lucide/svelte/icons/upload";
  import { toast } from "svelte-sonner";
  import { Button, Chip, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Notice, Section } from "@/design-system";
  import { showHidden } from "@/lib/hidden";
  import { BackendError, type ConfigScope, type HookItem, type HooksImport, type JsonValue, type SettingsLayerInfo, backend } from "@/lib/ipc";
  import { saveTextFile } from "@/lib/native";
  import { useCommand } from "@/lib/query";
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

  const listed = useCommand("hooks_list", () => ({ environment: session.environment, projectRoot }));
  // Hooks in settings files are listed by the page itself.
  const others = $derived((listed.data?.hooks ?? []).filter((hook) => hook.source !== "settings"));
  const sourceLabel: Record<HookItem["source"], string> = { settings: "Settings", plugin: "Plugin", skill: "Skill", agent: "Agent" };

  const environments = useEnvironments();
  const environment = $derived(environments.data?.find((item) => item.id === session.environment));
  const templates = $derived(environment ? templatesFor(platformOf(environment)) : []);

  const message = (error: unknown, fallback: string) => (error instanceof BackendError ? error.message : fallback);

  /** Adds hooks to the file being edited, after they have been reviewed. */
  async function add(hooks: JsonValue, summary: string): Promise<boolean> {
    if (!target) return false;
    try {
      const request = await backend.call("hooks_plan_add", { file: target.file, hooks });
      return await changes.apply(request, { feature: "hooks", summary, review: true, confirmLabel: "Add hook" });
    } catch (error) {
      toast.error(message(error, "The hooks could not be added."));
      return false;
    }
  }

  let choosing = $state(false);
  async function useTemplate(template: HookTemplate) {
    if (await add(hooksFor(template), `Added the ready-made hook "${template.name}"`)) choosing = false;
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
    if (imported && (await add(imported.hooks, "Added hooks from a file"))) imported = null;
  }
</script>

<div class="flex flex-wrap items-center gap-2">
  {#if target}
    <Button variant="outline" onclick={() => (choosing = true)}><Sparkles /> Ready-made hooks</Button>
    <Button variant="outline" onclick={() => fileInput?.click()}><Upload /> Import hooks</Button>
    <input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Hooks file to import" onchange={importFile} />
  {/if}
  {#if canExport && scope !== "effective"}
    <Button variant="outline" onclick={exportHooks}><Download /> Export hooks</Button>
  {/if}
</div>

{#if listed.error}
  <Notice tone="warning" title="Hooks from plugins, skills and agents could not be listed">
    {listed.error.message}
    <Button variant="outline" size="sm" class="ml-2" onclick={() => listed.refetch()}>Try again</Button>
  </Notice>
{/if}
{#if listed.data && listed.data.problems.length > 0}
  <Notice tone="warning" title="Some hooks are not written in a way Claude Code can use">
    <ul class="flex flex-col gap-1">
      {#each listed.data.problems as problem, index (index)}<li>{problem}</li>{/each}
    </ul>
  </Notice>
{/if}

{#if others.length > 0}
  <Section title="From plugins, skills and agents" description="These come with what provides them and are changed there, not here.">
    {#each others as hook, index (index)}
      <div class="px-4 py-3" data-testid="provided-hook">
        <code class="text-fg block text-xs break-all whitespace-pre-wrap">{showHidden(hook.shown ?? "A kind of hook the app cannot describe.")}</code>
        <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
          <Chip>{sourceLabel[hook.source]}: {hook.origin}</Chip>
          <Chip mono>{hook.event}</Chip>
          <Chip mono>{hook.matcher === "" || hook.matcher === "*" ? "always" : `when ${hook.matcher}`}</Chip>
          {#if !hook.active}<Chip tone="warning">Plugin turned off</Chip>{/if}
        </div>
        {#if hook.warning}
          <p class="text-danger-fg mt-2 flex items-start gap-1.5 text-xs"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /><span>{hook.warning}</span></p>
        {/if}
      </div>
    {/each}
  </Section>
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
          <span class="text-fg text-sm font-medium">{template.name}</span>
          <p class="text-fg-muted text-xs">{template.description} Needs: {template.needs}</p>
          <code class="bg-sunken rounded-control text-fg block px-3 py-2 text-xs break-all whitespace-pre-wrap">{template.command}</code>
          <div><Button variant="outline" size="sm" disabled={changes.busy} aria-label={`Add: ${template.name}`} onclick={() => useTemplate(template)}>Add</Button></div>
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
          {#if entry.warning}<p class="text-danger-fg text-xs">{entry.warning}</p>{/if}
        </div>
      {/each}
    </div>
    <DialogFooter>
      <Button variant="outline" onclick={() => (imported = null)}>Cancel</Button>
      <Button disabled={changes.busy} onclick={addImported}>Review and add</Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
