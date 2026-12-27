<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Upload from "@lucide/svelte/icons/upload";
  import { toast } from "svelte-sonner";
  import {
    Button,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    Notice,
    Row,
    Section,
  } from "@/design-system";
  import { BackendError, type ImportedPrefs, backend } from "@/lib/ipc";
  import { saveTextFile } from "@/lib/native";
  import { PREF_KEYS, type PrefKey } from "@/lib/preferences";
  import { platform } from "@/stores/platform.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { describeImport } from "./model";

  /** The keys a preferences file carries. The project order stays on this computer. */
  const SHARED: PrefKey[] = [PREF_KEYS.shortcuts, PREF_KEYS.sidebar, PREF_KEYS.dashboard];

  let fileInput = $state<HTMLInputElement | null>(null);
  let pending = $state<{ name: string; imported: ImportedPrefs } | null>(null);
  let applying = $state(false);

  function report(error: unknown, fallback: string) {
    toast.error(error instanceof BackendError ? error.message : fallback);
  }

  async function exportFile() {
    try {
      // Any change still on its way is saved first, so the file holds it.
      await preferences.whenSaved();
      const file = await backend.call("prefs_export");
      const outcome = await saveTextFile(file.name, file.text);
      if (outcome.kind === "saved") toast.success(`Saved your preferences to ${outcome.path}`);
      else if (outcome.kind === "downloaded") toast.success(`Downloaded ${file.name}`);
    } catch (error) {
      report(error, "Your preferences could not be exported.");
    }
  }

  // The chosen file is read here and checked by the backend. Nothing changes until "Apply".
  async function importFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    // Cleared so that choosing the same file again is noticed.
    input.value = "";
    if (!file) return;
    if (file.size > 256 * 1024) {
      toast.error("That file is too large to be a preferences file.");
      return;
    }
    try {
      pending = { name: file.name, imported: await backend.call("prefs_import", { text: await file.text() }) };
    } catch (error) {
      report(error, "That file could not be read as preferences.");
    }
  }

  async function apply() {
    if (!pending) return;
    const before = preferences.snapshot(SHARED);
    applying = true;
    try {
      // A part that could not be saved has already said so, and shows what is stored.
      if (await preferences.applyEntries(pending.imported.entries)) {
        toast.success("Imported your preferences", { action: { label: "Undo", onClick: () => void preferences.applyEntries(before) } });
      }
      pending = null;
    } finally {
      applying = false;
    }
  }
</script>

<Section title="Export and import" description="Keep your shortcuts, sidebar and Overview in a file, or bring them in from one, for instance on another computer.">
  <Row title="Export" description="Saves them to a file. The order of your projects stays on this computer.">
    {#snippet control()}
      <Button variant="outline" size="sm" onclick={exportFile}><Download /> Export…</Button>
    {/snippet}
  </Row>
  <Row title="Import" description="Reads a file, shows what it would change, and changes nothing until you apply it.">
    {#snippet control()}
      <input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Preferences file to import" onchange={importFile} />
      <Button variant="outline" size="sm" onclick={() => fileInput?.click()}><Upload /> Import…</Button>
    {/snippet}
  </Row>
</Section>

<Dialog open={pending !== null} onOpenChange={(open) => !open && (pending = null)}>
  <DialogContent class="sm:max-w-lg">
    {#if pending}
      <DialogHeader>
        <DialogTitle>Import preferences from {pending.name}?</DialogTitle>
        <DialogDescription>Applying replaces what is listed below. You can undo it afterwards.</DialogDescription>
      </DialogHeader>
      <dl class="bg-sunken rounded-control divide-line-subtle divide-y">
        {#each describeImport(pending.imported.entries, platform.os) as area (area.key)}
          <div class="flex items-baseline justify-between gap-4 px-3 py-2">
            <dt class="text-fg font-medium">{area.title}</dt>
            <dd class="text-fg-muted text-right">{area.change}</dd>
          </div>
        {/each}
      </dl>
      {#if pending.imported.notes.length > 0}
        <Notice tone="info" title="Good to know">
          <ul class="list-disc pl-4">
            {#each pending.imported.notes as note (note)}<li>{note}</li>{/each}
          </ul>
        </Notice>
      {/if}
      <DialogFooter>
        <Button variant="outline" onclick={() => (pending = null)}>Cancel</Button>
        <Button onclick={apply} disabled={applying || pending.imported.entries.length === 0}>Apply</Button>
      </DialogFooter>
    {/if}
  </DialogContent>
</Dialog>
