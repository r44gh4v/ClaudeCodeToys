<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Eraser from "@lucide/svelte/icons/eraser";
  import History from "@lucide/svelte/icons/history";
  import { tick, untrack } from "svelte";
  import { toast } from "svelte-sonner";
  import { Button, EmptyState, ErrorState, Input, Label, LoadingRows, Page, Row, Select, SelectContent, SelectItem, SelectTrigger } from "@/design-system";
  import { groupHistory, itemOf, stepCount } from "@/lib/history";
  import { BackendError, backend } from "@/lib/ipc";
  import { dateTime, relativeTime } from "@/lib/format";
  import { refresh, useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { session } from "@/stores/session.svelte";
  import BatchView from "./BatchView.svelte";
  import DeleteHistoryDialog from "./DeleteHistoryDialog.svelte";
  import EntryView from "./EntryView.svelte";
  import { kindMeta } from "./kinds";
  import { RETENTION_KEY, keepDaysOf, retentionChoices } from "./model";

  // The list grows a step at a time. Searching happens in the backend, so it
  // reaches changes that are not listed yet.
  const PAGE = 300;
  let limit = $state(PAGE);
  let typed = $state("");
  let search = $state("");
  $effect(() => {
    const next = typed.trim();
    const timer = setTimeout(() => {
      if (next === search) return;
      search = next;
      limit = PAGE;
    }, 250);
    return () => clearTimeout(timer);
  });
  const entries = useCommand("history_list", () => ({ environment: session.environment, path: null, search: search || null, limit }), { keepPrevious: true });
  const items = $derived(groupHistory(entries.data ?? []));
  const mayHaveOlder = $derived((entries.data?.length ?? 0) >= limit);

  // The list, and one change of it in its place: a change of several files by
  // its batch, a change of one file by its entry, both kept in the address.
  const query = $derived(router.location.query);
  const selectedBatch = $derived(query.batch ?? null);
  const selectedId = $derived(selectedBatch === null ? (query.id ?? null) : null);
  const openItem = $derived(selectedId === null ? undefined : itemOf(items, selectedId));
  const open = $derived(selectedBatch ?? selectedId);
  // The row the open change belongs to, which a step of a larger change shares with it.
  const openRow = $derived(
    selectedBatch !== null
      ? router.href("history", { batch: selectedBatch })
      : openItem?.kind === "batch"
        ? router.href("history", { batch: openItem.batch })
        : selectedId !== null
          ? router.href("history", { id: selectedId })
          : null,
  );

  // The keyboard goes with what is shown: to the way back when a change opens,
  // and to its row when the list returns.
  let back = $state<HTMLElement | null>(null);
  let list = $state<HTMLElement>();
  let from: string | null = untrack(() => openRow);
  let before = untrack(() => open);
  $effect(() => {
    const now = open;
    const row = openRow;
    if (row !== null) from = row;
    if (now === before) return;
    before = now;
    void tick().then(() => {
      if (now === null) {
        list?.querySelector<HTMLElement>(`a[href="${CSS.escape(from ?? "")}"]`)?.focus();
        return;
      }
      back?.closest("[data-page-body]")?.scrollTo?.(0, 0);
      back?.focus({ preventScroll: true });
    });
  });

  function fileName(path: string): string {
    return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
  }

  // How long history is kept: an app preference, applied when the app starts.
  const prefs = useCommand("prefs_all", () => null);
  const keepDays = $derived(keepDaysOf(prefs.data));
  const choices = $derived(retentionChoices(keepDays));
  const keepValue = $derived(keepDays === null ? "forever" : String(keepDays));

  async function setKeep(value: string) {
    if (value === keepValue) return;
    const days = value === "forever" ? null : Number(value);
    try {
      await backend.call("prefs_set", { key: RETENTION_KEY, value: days === null ? null : { keepDays: days } });
      await refresh("prefs_all");
      const label = choices.find((choice) => choice.value === value)?.label ?? "";
      toast.success(days === null ? "History is kept until you delete it" : `History is kept ${label.toLowerCase()}`, {
        description: days === null ? undefined : "Older changes are deleted each time ClaudeCodeToys starts.",
      });
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "That could not be saved.");
    }
  }

  let deleting = $state(false);
</script>

<Page
  title="History"
  description="Every change ClaudeCodeToys made to a configuration file, with a way to put the file back."
  toolbar={open === null ? filters : undefined}
>
  {#snippet actions()}
    <!-- Always offered: it covers every environment, not only the one listed here. -->
    <Button variant="outline" onclick={() => (deleting = true)}><Eraser /> Delete history…</Button>
  {/snippet}

  {#if open !== null}
    <div class="flex flex-col gap-4">
      <Button bind:ref={back} variant="ghost" class="self-start" href={router.href("history")}><ArrowLeft /> All changes</Button>
      {#if selectedBatch}
        {#key selectedBatch}
          <BatchView batch={selectedBatch} />
        {/key}
      {:else if selectedId}
        {#key selectedId}
          <EntryView id={selectedId} item={openItem} />
        {/key}
      {/if}
    </div>
  {/if}

  <!-- Kept while a change is open, so that coming back finds the list as it was. -->
  <div class="flex flex-col gap-3" bind:this={list} hidden={open !== null}>
    {#if entries.isPending}
      <LoadingRows rows={5} label="Loading history" />
    {:else if entries.error}
      <ErrorState message={entries.error.message} detail={entries.error.detail} onretry={() => entries.refetch()} />
    {:else if items.length === 0 && search}
      <EmptyState icon={History} title="No change matches" description="Try part of a file name, or a word from the change. Only changes in this environment are searched." />
    {:else if items.length === 0}
      <EmptyState icon={History} title="No changes yet" description="Change a setting and it appears here, with the exact difference and a way to undo it." />
    {:else}
      <ol aria-label="Changes, newest first" class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" data-rows>
        {#each items as item (item.kind === "single" ? item.entry.id : `batch:${item.batch}`)}
          <li class="overflow-hidden">
            {#if item.kind === "single"}
              {const entry = $derived(item.entry)}
              <Row title={entry.summary} href={router.href("history", { id: entry.id })}>
                {#snippet meta()}
                  <span class="text-fg-muted text-xs" title={dateTime(entry.at)}>{relativeTime(entry.at)}</span>
                  <span class="text-fg-muted text-xs">{kindMeta[entry.kind].label}</span>
                  <code class="text-fg-subtle min-w-0 text-xs wrap-anywhere" title={entry.file.path}>{fileName(entry.file.path)}</code>
                {/snippet}
                {#snippet control()}{@render lines(entry.linesAdded, entry.linesRemoved)}{/snippet}
              </Row>
            {:else}
              <Row title={item.title} href={router.href("history", { batch: item.batch })}>
                {#snippet meta()}
                  <span class="text-fg-muted text-xs" title={dateTime(item.at)}>{relativeTime(item.at)}</span>
                  <span class="text-fg-muted text-xs">{stepCount(item.steps.length)}</span>
                {/snippet}
                {#snippet control()}{@render lines(item.linesAdded, item.linesRemoved)}{/snippet}
              </Row>
            {/if}
          </li>
        {/each}
      </ol>
      {#if mayHaveOlder}
        <p class="text-fg-muted px-row-x text-xs" role="status">The newest {entries.data?.length} steps are listed. Older ones are kept.</p>
        <!-- Not disabled while it reads: that would take the keyboard off it. -->
        <Button variant="outline" size="sm" class="mx-row-x self-start" aria-disabled={entries.isFetching} onclick={() => !entries.isFetching && (limit += PAGE)}>
          Show older changes
        </Button>
      {/if}
    {/if}
    <p class="text-fg-muted px-row-x text-xs">Changes made by running the claude command, or outside the app, are not recorded.</p>
  </div>
</Page>

{#snippet filters()}
  <Input type="search" bind:value={typed} aria-label="Search history by file or description" placeholder="Search by file or description" class="min-w-48 flex-1" />
  <!-- One item, so the name never wraps away from its choice. -->
  <span class="flex items-center gap-2">
    <Label for="history-keep" class="text-fg-muted">Keep changes</Label>
    <Select type="single" value={keepValue} onValueChange={setKeep}>
      <SelectTrigger id="history-keep" class="w-52">{choices.find((choice) => choice.value === keepValue)?.label}</SelectTrigger>
      <SelectContent>
        {#each choices as choice (choice.value)}
          <SelectItem value={choice.value} label={choice.label}>{choice.label}</SelectItem>
        {/each}
      </SelectContent>
    </Select>
  </span>
  <span class="text-fg-muted basis-full text-xs">
    {keepDays === null ? "The default: nothing is deleted unless you delete it." : "Older changes are deleted each time ClaudeCodeToys starts."}
  </span>
{/snippet}

{#snippet lines(added: number, removed: number)}
  <span class="text-xs tabular-nums">
    <span class="text-success-fg">+{added}</span>
    <span class="text-danger-fg">−{removed}</span>
  </span>
{/snippet}

<DeleteHistoryDialog bind:open={deleting} />
