<!--
  Stays at the top of the window while the app's own database cannot be
  used: what is wrong, what it means, and the way out.
-->
<script lang="ts">
  import { toast } from "svelte-sonner";
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Notice } from "@/design-system";
  import { BackendError, backend } from "@/lib/ipc";
  import { refreshAll, useCommand } from "@/lib/query";

  const status = useCommand("database_status", () => null, { staleTime: Infinity });
  const problem = $derived(status.data?.problem ?? null);

  const causes = {
    damaged: "The database file is damaged.",
    newer: "The database was written by a newer version of ClaudeCodeToys. Updating the app is the best way out.",
    upgrade: "The database could not be upgraded for this version of the app. Starting fresh keeps the old one beside it.",
    unavailable: "The database could not be opened. Check that its folder can be written to and the disk is not full, then start the app again.",
  };

  let confirming = $state(false);
  let working = $state(false);

  async function startFresh() {
    working = true;
    try {
      await backend.call("database_start_fresh");
      confirming = false;
      await refreshAll();
      toast.success("A new database was started", { description: "The old one was kept beside it." });
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "A new database could not be started.");
    } finally {
      working = false;
    }
  }
</script>

{#if problem && status.data}
  <Notice tone="danger" title="History and preferences cannot be saved" class="m-3 mb-0 shrink-0">
    {causes[problem]} Until this is solved, ClaudeCodeToys changes none of your configuration files, and anything you arrange in the app is lost when it closes.
    <span class="mt-1 block font-mono text-xs break-all">{status.data.path}</span>
    {#if status.data.detail}<span class="block font-mono text-xs break-all">{status.data.detail}</span>{/if}
    {#snippet actions()}
      {#if problem !== "unavailable"}
        <Button variant="outline" size="sm" onclick={() => (confirming = true)}>Start fresh</Button>
      {/if}
    {/snippet}
  </Notice>
{/if}

<Dialog bind:open={confirming}>
  <DialogContent class="sm:max-w-md">
    <DialogHeader>
      <DialogTitle>Start with an empty database?</DialogTitle>
      <DialogDescription>
        The old database is renamed and kept in the same folder. History, profiles, projects and preferences start empty. Your configuration files are not touched.
      </DialogDescription>
    </DialogHeader>
    <DialogFooter>
      <Button variant="outline" onclick={() => (confirming = false)}>Cancel</Button>
      <Button disabled={working} onclick={startFresh}>Start fresh</Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
