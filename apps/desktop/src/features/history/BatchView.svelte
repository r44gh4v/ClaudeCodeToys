<!--
  A change that touched several files, such as renaming a skill with
  everything in its folder: its steps, which files changed since, and
  Undo all, which takes every step back newest first as one change.
-->
<script lang="ts">
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { Button, Card, Chip, ErrorState, LoadingRows, Row, Section } from "@/design-system";
  import { dateTime } from "@/lib/format";
  import { batchTitle, stepCount, stepLabel } from "@/lib/history";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { kindNamed } from "./kinds";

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
      <Card class="flex flex-wrap items-center gap-x-8 gap-y-3">
        <div class="min-w-0 flex-1 basis-60">
          <h2 class="text-fg text-lg wrap-anywhere">{title}</h2>
          <div class="text-fg-muted mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
            <Chip>{stepCount(steps.length)}</Chip>
            {#if newest}
              <span title={`Made by the ${newest.feature} part of the app`}>{dateTime(newest.at)}</span>
            {/if}
          </div>
        </div>
        <Button class="ml-auto" disabled={data.undone || data.problems.length > 0 || changes.busy} onclick={() => changes.undoBatch(batch, data.state)}>
          <Undo2 /> Undo all
        </Button>
      </Card>

      <!-- One thing to know at a time: what stands in the way comes before what Undo all would do. -->
      {#if data.problems.length > 0}
        <Section>
          <div role="alert" class="*:rounded-[inherit]">
            <Row title="This change cannot be undone as a whole" description={data.problems.join(" ")} mark="danger" />
          </div>
        </Section>
      {:else if data.undone}
        <Section>
          <div role="status" class="*:rounded-[inherit]">
            <Row title="Nothing to undo" description="Every file already matches how it was before this change, so there is nothing to undo." />
          </div>
        </Section>
      {:else if changedSince > 0}
        <Section>
          <div role="alert" class="*:rounded-[inherit]">
            <Row
              title={changedSince === 1 ? "One file was changed after this" : `${changedSince} files were changed after this`}
              description={`Undo all puts ${changedSince === 1 ? "it back as it was" : "them back as they were"} before this change too. The later ${changedSince === 1 ? "version stays" : "versions stay"} in History.`}
              mark="warning"
            />
          </div>
        </Section>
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
                {#if kindNamed(step.entry.kind)}<span class="text-fg-muted text-xs">{kindNamed(step.entry.kind)}</span>{/if}
                <span class="text-fg-muted text-xs tabular-nums">+{step.entry.linesAdded} −{step.entry.linesRemoved}</span>
              {/snippet}
            </Row>
          </li>
        {/each}
      </ol>
    </div>
  </div>
{/if}
