<script lang="ts">
  import { toast } from "svelte-sonner";
  import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    Button,
    CopyButton,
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
  import { useCommand } from "@/lib/query";
  import { drafts } from "@/stores/drafts.svelte";
  import { platform } from "@/stores/platform.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { appearance } from "@/themes/appearance.svelte";
  import { DEFAULT_LOOK, describeImport } from "./model";
  import PathText from "./PathText.svelte";

  /**
   * What the app keeps for itself: the preferences as a file, the way back to
   * how they started, and the folder that holds everything.
   */

  /** The keys a preferences file carries. The project order stays on this computer. */
  const SHARED: PrefKey[] = [PREF_KEYS.shortcuts, PREF_KEYS.sidebar, PREF_KEYS.dashboard];

  let fileInput = $state<HTMLInputElement | null>(null);
  let pending = $state<{ name: string; imported: ImportedPrefs } | null>(null);
  let applying = $state(false);
  let restoring = $state(false);
  let removing = $state(false);

  const data = useCommand("app_data", () => null, { staleTime: Infinity });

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

  function restoreDefaults() {
    restoring = false;
    // A part that could not be read already shows its defaults, and what is stored is left alone.
    const keys = SHARED.filter((key) => !preferences.unreadable.includes(key));
    const before = preferences.snapshot(keys);
    const { mode, density, face, motion } = appearance.settings;
    appearance.update(DEFAULT_LOOK);
    void preferences.applyEntries(keys.map((key) => ({ key, value: null }))).then((saved) => {
      if (!saved) return;
      toast.success("Your preferences are back to how they started", {
        action: {
          label: "Undo",
          onClick: () => {
            appearance.update({ mode, density, face, motion });
            void preferences.applyEntries(before);
          },
        },
      });
    });
  }

  function openFolder() {
    backend.call("app_data_reveal").catch((error) => report(error, "The folder could not be opened."));
  }

  async function remove() {
    // The app quits without the window's own close question.
    if (!(await drafts.confirmLeave())) return;
    backend.call("app_data_remove").then(
      () => toast.success("ClaudeCodeToys is closing and will remove its data."),
      (error) => report(error, "The data could not be removed."),
    );
  }
</script>

<Section title="Data">
  <Row title="Export" description="Saves your shortcuts, sidebar and Overview to a file. The order of your projects stays on this computer.">
    {#snippet control()}
      <Button variant="outline" onclick={exportFile}>Export</Button>
    {/snippet}
  </Row>
  <Row title="Import" description="Reads such a file, shows what it would change, and changes nothing until you apply it.">
    {#snippet control()}
      <input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Preferences file to import" onchange={importFile} />
      <Button variant="outline" onclick={() => fileInput?.click()}>Import</Button>
    {/snippet}
  </Row>
  <Row title="Restore defaults" description="Appearance, shortcuts, sidebar and Overview go back to how they started. Claude Code is not changed.">
    {#snippet control()}
      <Button variant="outline" onclick={() => (restoring = true)}>Restore defaults</Button>
    {/snippet}
  </Row>
  {#if data.data}
    {const found = $derived(data.data)}
    <Row title="Data folder" description="History, backups, preferences and your own templates are stored here, on this computer only.">
      {#snippet meta()}
        <PathText path={found.folder} class="text-fg-muted text-xs" />
      {/snippet}
      {#snippet control()}
        <CopyButton text={found.folder} ariaLabel="Copy the data folder path" />
        <Button variant="outline" onclick={openFolder}>Open folder</Button>
      {/snippet}
    </Row>
    <Row
      title="Remove app data"
      description={found.unavailable ?? "Deletes what ClaudeCodeToys keeps for itself and then closes it, for example before uninstalling. Claude Code's files are not touched."}
    >
      {#snippet control()}
        {#if !found.unavailable}
          <Button variant="outline" class="text-danger-fg" aria-label="Remove app data" onclick={() => (removing = true)}>Remove</Button>
        {/if}
      {/snippet}
    </Row>
  {/if}
</Section>

<AlertDialog open={restoring} onOpenChange={(open) => (restoring = open)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Restore defaults?</AlertDialogTitle>
      <AlertDialogDescription>
        Appearance, shortcuts, sidebar and Overview go back to how they started. You can undo it right afterwards. Claude Code is not changed.
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Cancel</AlertDialogCancel>
      <AlertDialogAction onclick={restoreDefaults}>Restore defaults</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>

<AlertDialog open={removing} onOpenChange={(open) => (removing = open)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Remove all of ClaudeCodeToys's data?</AlertDialogTitle>
      <AlertDialogDescription>
        History, backups, preferences, profiles, your own templates and copies of MCP servers whose change did not finish are deleted for good, and the app closes. Claude Code's settings and files stay as they are.
      </AlertDialogDescription>
    </AlertDialogHeader>
    <ul aria-label="What is deleted" class="text-fg-muted flex flex-col gap-1 text-xs">
      {#each data.data?.removes ?? [] as place (place)}
        <li><PathText path={place} /></li>
      {/each}
    </ul>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep my data</AlertDialogCancel>
      <AlertDialogAction variant="destructive" onclick={remove}>Remove and close</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>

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
