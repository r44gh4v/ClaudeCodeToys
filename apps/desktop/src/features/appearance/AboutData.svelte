<script lang="ts">
  import ExternalLink from "@lucide/svelte/icons/external-link";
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
    DialogHeader,
    DialogTitle,
    Row,
  } from "@/design-system";
  import { BackendError, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { drafts } from "@/stores/drafts.svelte";

  const data = useCommand("app_data", () => null, { staleTime: Infinity });

  let confirming = $state(false);
  let licensing = $state(false);
  const licenses = useCommand("app_licenses", () => null, { staleTime: Infinity });

  function report(error: unknown, title: string) {
    toast.error(title, { description: error instanceof BackendError ? error.message : undefined });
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

  function openPrivacy(url: string) {
    backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: `The page is at ${url}` }));
  }
</script>

{#if data.data}
  {const found = $derived(data.data)}
  <Row title="Your data" description="History, backups, preferences and your own themes and templates are stored here, on this computer only.">
    {#snippet meta()}
      <code class="text-fg-muted text-xs break-all">{found.folder}</code>
    {/snippet}
    {#snippet control()}
      <CopyButton text={found.folder} ariaLabel="Copy the data folder path" />
      <Button variant="outline" size="sm" onclick={openFolder} aria-label="Open the data folder">Open</Button>
    {/snippet}
  </Row>
  <Row
    title="Remove app data"
    description={found.unavailable ?? "Deletes what ClaudeCodeToys keeps for itself and then closes it, for example before uninstalling. Claude Code's files are not touched."}
  >
    {#snippet control()}
      {#if !found.unavailable}
        <Button variant="outline" size="sm" onclick={() => (confirming = true)}>Remove app data…</Button>
      {/if}
    {/snippet}
  </Row>
{/if}
{#if licenses.data}
  {const texts = $derived(licenses.data)}
  <Row title="Licences and privacy" description="The licence of ClaudeCodeToys and of what it is built from, and what it keeps and sends.">
    {#snippet control()}
      <Button variant="outline" size="sm" onclick={() => (licensing = true)}>View licences</Button>
      <Button variant="outline" size="sm" onclick={() => openPrivacy(texts.privacyUrl)}>Privacy <ExternalLink /></Button>
    {/snippet}
  </Row>

  <Dialog open={licensing} onOpenChange={(open) => (licensing = open)}>
    <DialogContent class="sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>Licences</DialogTitle>
        <DialogDescription>
          {texts.thirdParty ? "ClaudeCodeToys, then the third-party code it includes." : "This copy was not built for release, so it does not carry the third-party licence texts."}
        </DialogDescription>
      </DialogHeader>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre tabindex="0" aria-label="Licence texts" class="text-fg-muted max-h-[60vh] overflow-auto font-mono text-xs whitespace-pre-wrap">{[texts.notice, texts.license, texts.thirdParty].filter(Boolean).join("\n\n")}</pre>
    </DialogContent>
  </Dialog>
{/if}

<AlertDialog open={confirming} onOpenChange={(open) => (confirming = open)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Remove all of ClaudeCodeToys's data?</AlertDialogTitle>
      <AlertDialogDescription>
        History, backups, preferences, profiles and your own themes and templates are deleted for good, and the app closes. Claude Code's settings and files stay as they are.
      </AlertDialogDescription>
    </AlertDialogHeader>
    <ul aria-label="What is deleted" class="text-fg-muted flex flex-col gap-1 text-xs">
      {#each data.data?.removes ?? [] as place (place)}
        <li><code class="break-all">{place}</code></li>
      {/each}
    </ul>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep my data</AlertDialogCancel>
      <AlertDialogAction onclick={remove}>Remove and close</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
