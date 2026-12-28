<!--
  One recorded change of one file: what it did, and what restoring the
  version before it would do now. A step of a larger change says so and
  leads to the whole change.
-->
<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Undo2 from "@lucide/svelte/icons/undo-2";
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
    DiffView,
    ErrorState,
    LoadingRows,
    Notice,
  } from "@/design-system";
  import { dateTime } from "@/lib/format";
  import { type HistoryItem, stepCount } from "@/lib/history";
  import { BackendError, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { kindMeta } from "./kinds";

  interface Props {
    id: string;
    /** The row of the list that holds this entry, when it is listed. */
    item: HistoryItem | undefined;
  }

  let { id, item }: Props = $props();

  /** Warnings about what the earlier version itself would bring back. */
  const RESTORE_CODES = ["restore.invalid", "settings.value.restored"];

  const detail = useCommand("history_detail", () => ({ id }));
  const group = $derived(item?.kind === "batch" ? item : null);

  /** Why saving a copy needs a second yes, while that question is open. */
  let secretsQuestion = $state<string | null>(null);

  async function saveCopy(confirmed: boolean) {
    secretsQuestion = null;
    try {
      const saved = await backend.call("history_export", { id, confirmed });
      if (saved.path) toast.success("Saved a copy of the earlier version", { description: saved.path });
    } catch (error) {
      const failure = error instanceof BackendError ? error : null;
      if (failure?.code === "CONFIRMATION_REQUIRED") secretsQuestion = failure.message;
      else toast.error(failure?.message ?? "The copy could not be saved.", { description: failure?.detail ?? undefined });
    }
  }
</script>

{#if detail.isPending}
  <LoadingRows rows={3} label="Loading the change" />
{:else if detail.error}
  <ErrorState message={detail.error.message} detail={detail.error.detail} onretry={() => detail.refetch()} />
{:else if detail.data}
  {const entry = $derived(detail.data.entry)}
  {const batch = $derived(entry.batch)}
  {const restore = $derived(detail.data.restorePreview)}
  <div class="flex flex-col gap-4">
    {#if batch}
      <Notice title="One step of a larger change">
        {#if group}{group.title}, a change of {stepCount(group.steps.length)}.{/if}
        Restoring here puts back this file only; the whole change has Undo all.
        {#snippet actions()}
          <Button variant="outline" size="sm" href={router.href("history", { batch })}>See the whole change</Button>
        {/snippet}
      </Notice>
    {/if}

    <!-- The buttons move underneath when there is not room for both. -->
    <div class="flex flex-wrap items-start gap-4">
      <div class="min-w-48 flex-1 break-words">
        <h2 class="text-fg text-lg">{entry.summary}</h2>
        <div class="text-fg-muted mt-1 flex flex-wrap items-center gap-2">
          <Chip>{kindMeta[entry.kind].label}</Chip>
          <span>{dateTime(entry.at)}</span>
          <Chip title="The part of the app that made the change">{entry.feature}</Chip>
        </div>
        <code class="text-fg-muted mt-1.5 block text-xs break-all">{entry.file.path}</code>
      </div>
      <div class="flex flex-col items-end gap-2">
        <Button disabled={restore.unchanged || restore.problems.length > 0 || changes.busy} onclick={() => changes.undo(entry.id, detail.data?.currentRevision ?? null)}>
          <Undo2 />
          {batch ? "Restore this file only" : "Restore the version before this"}
        </Button>
        {#if entry.kind !== "created"}
          <Button variant="outline" size="sm" onclick={() => saveCopy(false)}>
            <Download />
            Save a copy of the earlier version
          </Button>
        {/if}
      </div>
    </div>

    {#if restore.problems.length > 0}
      <Notice tone="warning" title="This version cannot be put back right now">{restore.problems.join(" ")}</Notice>
    {/if}
    {#each restore.warnings.filter((warning) => RESTORE_CODES.includes(warning.code)) as warning (warning.message)}
      <Notice tone="warning">{warning.message}</Notice>
    {/each}

    {#if restore.unchanged}
      <Notice tone="info">The file already matches the version from before this change, so there is nothing to restore.</Notice>
    {/if}

    <div>
      <h3 class="text-fg mb-2 text-base">What changed</h3>
      <DiffView diff={detail.data.diff} maxHeight="26rem" />
    </div>

    {#if !restore.unchanged && restore.problems.length === 0}
      <div>
        <h3 class="text-fg mb-1 text-base">What restoring would do now</h3>
        <p class="text-fg-muted mb-2">The file may have changed since. This is the difference against how it is today.</p>
        <DiffView diff={restore.diff} maxHeight="18rem" />
      </div>
    {/if}
  </div>
{/if}

<AlertDialog open={secretsQuestion !== null} onOpenChange={(open) => !open && (secretsQuestion = null)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Save a copy that holds a secret?</AlertDialogTitle>
      <AlertDialogDescription>{secretsQuestion}</AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Cancel</AlertDialogCancel>
      <AlertDialogAction onclick={() => saveCopy(true)}>Save the copy</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
