<!--
  The user's own themes: every folder found in the data folder's themes
  folder, with what can be done to each. One that cannot be used is listed
  with the backend's reason and can only be deleted.
-->
<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Palette from "@lucide/svelte/icons/palette";
  import TextCursorInput from "@lucide/svelte/icons/text-cursor-input";
  import Trash2 from "@lucide/svelte/icons/trash-2";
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
    Chip,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    Input,
    Label,
    Notice,
    Row,
    Section,
  } from "@/design-system";
  import { BackendError, type UserTheme, backend } from "@/lib/ipc";
  import { saveTextFile } from "@/lib/native";
  import { appearance } from "@/themes/appearance.svelte";
  import { DEFAULT_THEME_ID } from "@/themes/registry";
  import { USER_PREFIX, userThemes } from "@/themes/user.svelte";
  import { modesLabel } from "./editor";

  interface Props {
    onedit: (theme: UserTheme) => void;
  }

  let { onedit }: Props = $props();

  const report = (error: unknown, fallback: string) => toast.error(error instanceof BackendError ? error.message : fallback);

  async function exportTheme(theme: UserTheme) {
    try {
      const file = await backend.call("themes_export", { id: theme.id });
      const outcome = await saveTextFile(file.name, file.text);
      if (outcome.kind === "cancelled") return;
      toast.success(outcome.kind === "saved" ? `Saved the theme to ${outcome.path}` : `Downloaded ${file.name}`, {
        description: "Anyone can add it to their own ClaudeCodeToys with Import.",
      });
    } catch (error) {
      report(error, "The theme could not be exported.");
    }
  }

  let renaming = $state<UserTheme | null>(null);
  let newName = $state("");
  let busy = $state(false);

  function startRename(theme: UserTheme) {
    newName = theme.name;
    renaming = theme;
  }

  async function rename() {
    if (!renaming) return;
    busy = true;
    try {
      const renamed = await backend.call("themes_rename", { id: renaming.id, name: newName.trim() });
      await appearance.refreshUserThemes();
      toast.success(`Renamed to "${renamed.name}"`);
      renaming = null;
    } catch (error) {
      report(error, "The theme could not be renamed.");
    } finally {
      busy = false;
    }
  }

  let deleting = $state<UserTheme | null>(null);

  async function remove() {
    const theme = deleting;
    deleting = null;
    if (!theme) return;
    try {
      // The theme in use goes back to the default first, so the window never shows a theme that is gone.
      if (appearance.settings.theme === `${USER_PREFIX}${theme.id}`) appearance.update({ theme: DEFAULT_THEME_ID });
      await backend.call("themes_delete", { id: theme.id });
      await appearance.refreshUserThemes();
      toast.success(`Deleted the theme "${theme.name}"`);
    } catch (error) {
      report(error, "The theme could not be deleted.");
    }
  }
</script>

<Section title="Your themes" description="Themes you made or added, kept in the themes folder of the application data folder shown under About. Export one to share it.">
  {#each userThemes.all as theme (theme.id)}
    {const inUse = $derived(appearance.settings.theme === `${USER_PREFIX}${theme.id}`)}
    <Row title={theme.name} description={theme.problem ? undefined : theme.description || undefined}>
      {#snippet leading()}
        <Palette class="text-fg-subtle size-4" aria-hidden="true" />
      {/snippet}
      {#snippet meta()}
        {#if theme.problem}
          <Chip tone="danger">Cannot be used</Chip>
        {:else}
          <Chip>{modesLabel(theme.modes)}</Chip>
          {#if inUse}<Chip tone="brand">In use</Chip>{/if}
        {/if}
        <code class="text-fg-subtle text-xs">themes/{theme.id}</code>
      {/snippet}
      {#snippet control()}
        {#if !theme.problem}
          <Button variant="outline" size="sm" onclick={() => onedit(theme)}><Pencil /> Edit</Button>
          <Button variant="ghost" size="icon-sm" aria-label={`Export ${theme.name}`} title="Export to a file" onclick={() => exportTheme(theme)}><Download /></Button>
          <Button variant="ghost" size="icon-sm" aria-label={`Rename ${theme.name}`} title="Rename" onclick={() => startRename(theme)}><TextCursorInput /></Button>
        {/if}
        <Button variant="ghost" size="icon-sm" aria-label={`Delete ${theme.name}`} title="Delete" onclick={() => (deleting = theme)}><Trash2 /></Button>
      {/snippet}
      {#snippet below()}
        {#if theme.problem}
          <Notice tone="danger" title="This theme cannot be used">{theme.problem}</Notice>
        {/if}
      {/snippet}
    </Row>
  {/each}
</Section>

<Dialog open={renaming !== null} onOpenChange={(open) => !open && (renaming = null)}>
  <DialogContent class="sm:max-w-md">
    {#if renaming}
      <form
        class="flex flex-col gap-4"
        onsubmit={(event) => {
          event.preventDefault();
          void rename();
        }}
      >
        <DialogHeader>
          <DialogTitle>Rename the theme "{renaming.name}"</DialogTitle>
          <DialogDescription>Only the name you see changes. Its folder keeps its name.</DialogDescription>
        </DialogHeader>
        <div class="flex flex-col gap-1.5">
          <Label for="theme-new-name">New name</Label>
          <Input id="theme-new-name" bind:value={newName} maxlength={60} autocomplete="off" />
        </div>
        <DialogFooter>
          <Button type="button" variant="outline" onclick={() => (renaming = null)}>Cancel</Button>
          <Button type="submit" disabled={busy || !newName.trim()}>Rename</Button>
        </DialogFooter>
      </form>
    {/if}
  </DialogContent>
</Dialog>

<AlertDialog open={deleting !== null} onOpenChange={(open) => !open && (deleting = null)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Delete the theme "{deleting?.name}"?</AlertDialogTitle>
      <AlertDialogDescription>
        Its files are removed from the data folder, and this cannot be undone here. Export it first if you may want it back.
        {#if deleting && appearance.settings.theme === `${USER_PREFIX}${deleting.id}`}It is in use, so the app goes back to its default theme.{/if}
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep it</AlertDialogCancel>
      <AlertDialogAction onclick={remove}>Delete</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
