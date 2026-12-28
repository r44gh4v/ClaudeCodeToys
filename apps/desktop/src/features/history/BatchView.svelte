<!--
  A change that touched several files, such as renaming a skill with
  everything in its folder: its steps, which files changed since, and
  Undo all, which takes every step back newest first as one change.
-->
<script lang="ts">
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { Button, Card, Chip, ErrorState, LoadingRows, Notice, Row } from "@/design-system";
  import { dateTime } from "@/lib/format";
  import { batchTitle, stepCount, stepLabel } from "@/lib/history";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { kindMeta } from "./kinds";

  interface Props {
    batch: string;
  }

  let { batch }: Props = $props();

  const detail = useCommand("history_batch", () => ({ batch }));
  const steps = $derived(detail.data?.steps ?? []);
  const title = $derived(batchTitle(steps.map((step) => step.entry.summary)));
  const changedSince = $derived(new Set(steps.filter((step) => step.changedSince).map((step) => step.entry.file.path)).size);
  const newest = $derived(steps.at(-1)?.entry);
</script>

{#if detail.isPending}
  <LoadingRows rows={3} label="Loading the change" />
{:else if detail.error}
  <ErrorState message={detail.error.message} detail={detail.error.detail} onretry={() => detail.refetch()} />
{:else if detail.data}
  {const data = $derived(detail.data)}
  <div class="gap-section flex flex-col">
    <div class="flex flex-col gap-3">
      <Card class="flex flex-col gap-3">
        <div class="min-w-0">
          <h2 class="text-fg text-lg wrap-anywhere">{title}</h2>
          <div class="text-fg-muted mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
            <Chip>{stepCount(steps.length)}</Chip>
            {#if newest}
              <span title={`Made by the ${newest.feature} part of the app`}>{dateTime(newest.at)}</span>
            {/if}
          </div>
        </div>
        <div>
          <Button disabled={data.undone || data.problems.length > 0 || changes.busy} onclick={() => changes.undoBatch(batch, data.state)}>
            <Undo2 /> Undo all
          </Button>
        </div>
      </Card>

      {#if data.undone}
        <Notice tone="info">Every file already matches how it was before this change, so there is nothing to undo.</Notice>
      {:else if changedSince > 0}
        <Notice tone="warning" title={changedSince === 1 ? "One file was changed after this" : `${changedSince} files were changed after this`}>
          Undo all puts {changedSince === 1 ? "it" : "them"} back as {changedSince === 1 ? "it was" : "they were"} before this change too. The later
          {changedSince === 1 ? "version stays" : "versions stay"} in History.
        </Notice>
      {/if}
      {#if data.problems.length > 0}
        <Notice tone="danger" title="This change cannot be undone as a whole">
          <ul class="list-disc pl-4">
            {#each data.problems as problem (problem)}<li>{problem}</li>{/each}
          </ul>
        </Notice>
      {/if}
    </div>

    <div class="flex flex-col gap-3">
      <div class="px-row-x">
        <h3 class="text-fg text-lg">Steps <span class="text-fg-subtle ml-1 text-base font-normal tabular-nums">{steps.length}</span></h3>
        <p class="text-fg-muted mt-0.5 text-xs">Undo all takes them back newest first, as one change you can undo too. Open a step to see exactly what it changed.</p>
      </div>
      <ol aria-label="Steps of this change, oldest first" class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" data-rows>
        {#each steps as step (step.entry.id)}
          <li class="overflow-hidden *:rounded-[inherit]">
            <Row title={stepLabel(step.entry.summary, title)} code={step.entry.file.path} href={router.href("history", { id: step.entry.id })}>
              {#snippet control()}
                {#if step.changedSince}<Chip tone="warning">Changed since</Chip>{/if}
                <span class="text-fg-muted text-xs">{kindMeta[step.entry.kind].label}</span>
                <span class="text-xs tabular-nums">
                  <span class="text-success-fg">+{step.entry.linesAdded}</span>
                  <span class="text-danger-fg">−{step.entry.linesRemoved}</span>
                </span>
              {/snippet}
            </Row>
          </li>
        {/each}
      </ol>
    </div>
  </div>
{/if}
