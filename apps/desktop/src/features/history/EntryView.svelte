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
    Card,
    Chip,
    DiffView,
    ErrorState,
    LoadingRows,
    Row,
    RowMenu,
    Section,
  } from "@/design-system";
  import { dateTime } from "@/lib/format";
  import { type HistoryItem, stepCount, stepLabel } from "@/lib/history";
  import { BackendError, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { kindMeta } from "./kinds";
  import { isReverse } from "./model";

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
  {const warnings = $derived(restore.warnings.filter((warning) => RESTORE_CODES.includes(warning.code)))}
  {const reverse = $derived(isReverse(detail.data.diff, restore.diff))}
  <div class="gap-section flex flex-col">
    <div class="flex flex-col gap-3">
      {#if batch}
        <Section>
          <!-- Which change it is a step of stands on the page of the whole change. -->
          <div title={group ? `${group.title}, a change of ${stepCount(group.steps.length)}` : undefined} class="*:rounded-[inherit]">
            <Row title="One step of a larger change" description="Restoring here puts back this file only.">
              {#snippet control()}<Button variant="outline" href={router.href("history", { batch })}>See the whole change</Button>{/snippet}
            </Row>
          </div>
        </Section>
      {/if}

      <Card class="flex flex-wrap items-center gap-x-8 gap-y-3">
        <div class="min-w-0 flex-1 basis-60">
          <h2 class="text-fg text-lg wrap-anywhere">{group ? stepLabel(entry.summary, group.title) : entry.summary}</h2>
          <div class="text-fg-muted mt-1 flex flex-wrap items-center gap-x-1.5 gap-y-1 text-xs">
            <Chip>{kindMeta[entry.kind].label}</Chip>
            <span class="text-fg-subtle" aria-hidden="true">·</span>
            <span title={`Made by the ${entry.feature} part of the app`}>{dateTime(entry.at)}</span>
          </div>
          <code class="text-fg-subtle mt-0.75 block text-xs wrap-anywhere">{entry.file.path}</code>
        </div>
        <div class="ml-auto flex flex-wrap items-center justify-end gap-2">
          <Button disabled={restore.unchanged || restore.problems.length > 0 || changes.busy} onclick={() => changes.undo(entry.id, detail.data?.currentRevision ?? null)}>
            <Undo2 />
            {batch ? "Restore this file only" : "Restore the version before this"}
          </Button>
          {#if entry.kind !== "created"}
            <RowMenu label="More for this change" items={[{ label: "Save a copy of the earlier version", icon: Download, onselect: () => void saveCopy(false) }]} boxed />
          {/if}
        </div>
      </Card>

      {#if restore.problems.length > 0}
        <Section>
          <div role="alert" class="*:rounded-[inherit]">
            <Row title="This version cannot be put back right now" description={restore.problems.join(" ")} mark="warning" />
          </div>
        </Section>
      {/if}
      {#if warnings.length > 0}
        <Section>
          <div role="alert" class="*:rounded-[inherit]">
            <Row title="Before you restore" description={warnings.map((warning) => warning.message).join(" ")} mark="warning" />
          </div>
        </Section>
      {/if}

      {#if restore.unchanged}
        <Section>
          <div role="status" class="*:rounded-[inherit]">
            <Row title="Nothing to restore" description="The file already matches the version from before this change, so there is nothing to restore." />
          </div>
        </Section>
      {/if}
    </div>

    <div class="flex flex-col gap-3">
      <h3 class="text-fg px-row-x text-lg">What changed</h3>
      <DiffView diff={detail.data.diff} maxHeight="26rem" />
    </div>

    {#if !restore.unchanged && restore.problems.length === 0}
      {#if reverse}
        <!-- The same lines the other way round say nothing new, so they wait to be asked for. -->
        {#snippet preview()}<DiffView diff={restore.diff} maxHeight="18rem" />{/snippet}
        <Section>
          <Row title="What restoring would do now" description="It takes back exactly what changed above." details={preview} />
        </Section>
      {:else}
        <div class="flex flex-col gap-3">
          <div class="px-row-x">
            <h3 class="text-fg text-lg">What restoring would do now</h3>
            <p class="text-fg-muted mt-0.5 text-xs">The file may have changed since. This is the difference against how it is today.</p>
          </div>
          <DiffView diff={restore.diff} maxHeight="18rem" />
        </div>
      {/if}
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
