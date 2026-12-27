<!--
  Deletes recorded changes older than a number of days, or all of them.
  It says how many will go, and that they can no longer be undone, before
  anything is deleted. The files themselves are never touched.
-->
<script lang="ts">
  import { toast } from "svelte-sonner";
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Input, Label, Notice, Segmented } from "@/design-system";
  import { BackendError, backend } from "@/lib/ipc";
  import { refreshAll, useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { MAX_DAYS, parseDays } from "./model";

  let { open = $bindable(false) }: { open: boolean } = $props();

  let which = $state<"older" | "all">("older");
  let daysText = $state("30");
  let working = $state(false);

  const days = $derived(parseDays(daysText));
  const valid = $derived(which === "all" || days !== null);
  const olderThanDays = $derived(which === "all" ? null : days);
  // Counted by the backend without deleting anything.
  const counted = useCommand("history_purge", () => ({ olderThanDays, dryRun: true }), { enabled: () => open && valid, staleTime: 0 });
  const count = $derived(valid ? (counted.data?.removed ?? null) : null);

  async function remove() {
    // Deleting all also removes the kept copies of the database, which can
    // hold history when the history here is empty.
    if (!valid || count === null || (count === 0 && which !== "all")) return;
    working = true;
    try {
      const result = await backend.call("history_purge", { olderThanDays, dryRun: false });
      open = false;
      router.replaceQuery({ id: undefined, batch: undefined });
      await refreshAll();
      toast.success(result.removed === 1 ? "Deleted 1 recorded step" : `Deleted ${result.removed} recorded steps`, {
        description: "Your files were not touched.",
      });
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "History could not be deleted.");
    } finally {
      working = false;
    }
  }
</script>

<Dialog bind:open>
  <DialogContent class="sm:max-w-md">
    <form
      class="flex flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void remove();
      }}
    >
      <DialogHeader>
        <DialogTitle>Delete history</DialogTitle>
        <DialogDescription>Your files stay as they are. What goes is the record of past changes, and with it the way to undo them.</DialogDescription>
      </DialogHeader>
      <div class="flex flex-col gap-1.5">
        <Label>Which changes</Label>
        <Segmented
          label="Which changes"
          value={which}
          options={[
            { value: "older", label: "Older than a number of days" },
            { value: "all", label: "All of them" },
          ]}
          onchange={(value) => (which = value)}
        />
      </div>
      {#if which === "older"}
        <div class="flex items-center gap-2">
          <Label for="delete-history-days">Older than</Label>
          <Input
            id="delete-history-days"
            inputmode="numeric"
            autocomplete="off"
            class="w-20 text-right tabular-nums"
            aria-describedby="delete-history-days-unit"
            aria-invalid={days === null ? "true" : undefined}
            bind:value={daysText}
          />
          <span id="delete-history-days-unit" class="text-fg-muted">days</span>
        </div>
      {/if}
      {#if !valid}
        <Notice>Type a whole number of days, from 1 to {MAX_DAYS}.</Notice>
      {:else if count === 0}
        <Notice>{which === "all" ? "There is no recorded change to delete. Any copy of the database kept beside it is removed." : "No recorded change is that old."}</Notice>
      {:else if count !== null}
        <Notice tone="warning">
          {count === 1 ? "1 recorded step" : `${count} recorded steps`} will be deleted. {count === 1 ? "It" : "They"} can no longer be undone.
          A change of several files counts one step for each file.
          {#if which === "all"}Copies of the database that the app kept beside it, which hold history too, are removed as well.{/if}
        </Notice>
      {/if}
      <DialogFooter>
        <Button type="button" variant="outline" onclick={() => (open = false)}>Cancel</Button>
        <Button type="submit" variant="destructive" disabled={working || count === null || (count === 0 && which !== "all")}>
          {count ? (count === 1 ? "Delete 1 step" : `Delete ${count} steps`) : "Delete"}
        </Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>
