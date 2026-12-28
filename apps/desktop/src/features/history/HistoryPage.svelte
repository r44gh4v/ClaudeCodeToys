<script lang="ts">
  import Eraser from "@lucide/svelte/icons/eraser";
  import History from "@lucide/svelte/icons/history";
  import Layers from "@lucide/svelte/icons/layers";
  import { toast } from "svelte-sonner";
  import { Button, EmptyState, ErrorState, Input, Label, LoadingRows, Page, Select, SelectContent, SelectItem, SelectTrigger } from "@/design-system";
  import { cn } from "@/lib/cn";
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

  // A change of several files is selected by its batch, a change of one file
  // by its entry. With neither in the address, the newest row is shown.
  const query = $derived(router.location.query);
  const first = $derived(items[0]);
  const selectedBatch = $derived(query.batch ?? (query.id === undefined && first?.kind === "batch" ? first.batch : null));
  const selectedId = $derived(selectedBatch === null ? (query.id ?? (first?.kind === "single" ? first.entry.id : null)) : null);
  // While one step of a change is open, its change stays marked in the list.
  const openItem = $derived(selectedId === null ? undefined : itemOf(items, selectedId));
  const markedBatch = $derived(selectedBatch ?? (openItem?.kind === "batch" ? openItem.batch : null));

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
  description="Each change ClaudeCodeToys makes to a configuration file is recorded with a copy of the file from before, so it can be put back. Changes made by running the claude command, or outside the app, are not recorded."
  wide
>
  {#snippet actions()}
    <!-- Always offered: it covers every environment, not only the one listed here. -->
    <Button variant="outline" onclick={() => (deleting = true)}><Eraser /> Delete history…</Button>
  {/snippet}
  {#snippet toolbar()}
    <Input type="search" bind:value={typed} aria-label="Search history by file or description" placeholder="Search by file or description" class="w-64" />
    <Label for="history-keep" class="text-fg-muted">Keep changes</Label>
    <Select type="single" value={keepValue} onValueChange={setKeep}>
      <SelectTrigger id="history-keep" class="w-52">{choices.find((choice) => choice.value === keepValue)?.label}</SelectTrigger>
      <SelectContent>
        {#each choices as choice (choice.value)}
          <SelectItem value={choice.value} label={choice.label}>{choice.label}</SelectItem>
        {/each}
      </SelectContent>
    </Select>
    <span class="text-fg-muted text-xs">
      {keepDays === null ? "The default: nothing is deleted unless you delete it." : "Older changes are deleted each time ClaudeCodeToys starts."}
    </span>
  {/snippet}

  {#if entries.isPending}
    <LoadingRows rows={5} label="Loading history" />
  {:else if entries.error}
    <ErrorState message={entries.error.message} detail={entries.error.detail} onretry={() => entries.refetch()} />
  {:else if items.length === 0 && search}
    <EmptyState icon={History} title="No change matches" description="Try part of a file name, or a word from the change. Only changes in this environment are searched." />
  {:else if items.length === 0}
    <EmptyState icon={History} title="No changes yet" description="Change a setting and it appears here, with the exact difference and a way to undo it." />
  {:else}
    <!-- One above the other where there is no room for both side by side. -->
    <div class="flex min-h-0 flex-col gap-6 md:flex-row md:items-start">
      <div class="flex w-full shrink-0 flex-col gap-2 md:w-[22rem]">
      <ol aria-label="Changes, newest first" class="bg-surface rounded-surface divide-line-subtle shadow-raised divide-y border-[length:var(--border-w)]">
        {#each items as item (item.kind === "single" ? item.entry.id : `batch:${item.batch}`)}
          {#if item.kind === "single"}
            {const entry = $derived(item.entry)}
            {const meta = $derived(kindMeta[entry.kind])}
            <li>
              <a
                href={router.href("history", { id: entry.id })}
                aria-current={entry.id === selectedId ? "true" : undefined}
                class={cn("flex items-start gap-3 px-3.5 py-2.5 transition-colors", entry.id === selectedId ? "bg-selected" : "hover:bg-hover")}
              >
                <meta.icon class="text-fg-subtle mt-0.5 size-4 shrink-0" />
                <div class="min-w-0 flex-1">
                  <div class="text-fg truncate font-medium" title={entry.summary}>{entry.summary}</div>
                  <div class="text-fg-muted mt-0.5 flex items-center gap-2 text-xs">
                    <span title={dateTime(entry.at)}>{relativeTime(entry.at)}</span>
                    <span class="truncate font-mono">{fileName(entry.file.path)}</span>
                  </div>
                </div>
                <span class="text-xs tabular-nums">
                  <span class="text-success-fg">+{entry.linesAdded}</span>
                  <span class="text-danger-fg">−{entry.linesRemoved}</span>
                </span>
              </a>
            </li>
          {:else}
            <li>
              <a
                href={router.href("history", { batch: item.batch })}
                aria-current={item.batch === markedBatch ? "true" : undefined}
                class={cn("flex items-start gap-3 px-3.5 py-2.5 transition-colors", item.batch === markedBatch ? "bg-selected" : "hover:bg-hover")}
              >
                <Layers class="text-fg-subtle mt-0.5 size-4 shrink-0" />
                <div class="min-w-0 flex-1">
                  <div class="text-fg truncate font-medium" title={item.title}>{item.title}</div>
                  <div class="text-fg-muted mt-0.5 flex items-center gap-2 text-xs">
                    <span title={dateTime(item.at)}>{relativeTime(item.at)}</span>
                    <span>{stepCount(item.steps.length)}</span>
                  </div>
                </div>
                <span class="text-xs tabular-nums">
                  <span class="text-success-fg">+{item.linesAdded}</span>
                  <span class="text-danger-fg">−{item.linesRemoved}</span>
                </span>
              </a>
            </li>
          {/if}
        {/each}
      </ol>
      {#if mayHaveOlder}
        <p class="text-fg-muted text-xs" role="status">The newest {entries.data?.length} steps are listed. Older ones are kept.</p>
        <Button variant="outline" size="sm" disabled={entries.isFetching} onclick={() => (limit += PAGE)}>Show older changes</Button>
      {/if}
      </div>

      <div class="w-full min-w-0 md:flex-1">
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
    </div>
  {/if}
</Page>

<DeleteHistoryDialog bind:open={deleting} />
