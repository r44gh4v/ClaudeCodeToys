<!--
  One recorded change of one file: what it did, and what restoring the
  version before it would do now. A step of a larger change says so and
  leads to the whole change.
-->
<script lang="ts">
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { Button, Chip, DiffView, ErrorState, LoadingRows, Notice } from "@/design-system";
  import { dateTime } from "@/lib/format";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { kindMeta } from "./kinds";
  import { type HistoryItem, stepCount } from "./model";

  interface Props {
    id: string;
    /** The row of the list that holds this entry, when it is listed. */
    item: HistoryItem | undefined;
  }

  let { id, item }: Props = $props();

  const detail = useCommand("history_detail", () => ({ id }));
  const group = $derived(item?.kind === "batch" ? item : null);
</script>

{#if detail.isPending}
  <LoadingRows rows={3} label="Loading the change" />
{:else if detail.error}
  <ErrorState message={detail.error.message} detail={detail.error.detail} onretry={() => detail.refetch()} />
{:else if detail.data}
  {const entry = $derived(detail.data.entry)}
  {const batch = $derived(entry.batch)}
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

    <div class="flex items-start gap-4">
      <div class="min-w-0 flex-1">
        <h2 class="text-fg text-lg">{entry.summary}</h2>
        <div class="text-fg-muted mt-1 flex flex-wrap items-center gap-2">
          <Chip>{kindMeta[entry.kind].label}</Chip>
          <span>{dateTime(entry.at)}</span>
          <Chip title="The part of the app that made the change">{entry.feature}</Chip>
        </div>
        <code class="text-fg-muted mt-1.5 block text-xs break-all">{entry.file.path}</code>
      </div>
      <Button disabled={detail.data.restorePreview.unchanged || changes.busy} onclick={() => changes.undo(entry.id)}>
        <Undo2 />
        {batch ? "Restore this file only" : "Restore the version before this"}
      </Button>
    </div>

    {#if detail.data.restorePreview.unchanged}
      <Notice tone="info">The file already matches the version from before this change, so there is nothing to restore.</Notice>
    {/if}

    <div>
      <h3 class="text-fg mb-2 text-base">What changed</h3>
      <DiffView diff={detail.data.diff} maxHeight="26rem" />
    </div>

    {#if !detail.data.restorePreview.unchanged}
      <div>
        <h3 class="text-fg mb-1 text-base">What restoring would do now</h3>
        <p class="text-fg-muted mb-2">The file may have changed since. This is the difference against how it is today.</p>
        <DiffView diff={detail.data.restorePreview.diff} maxHeight="18rem" />
      </div>
    {/if}
  </div>
{/if}
