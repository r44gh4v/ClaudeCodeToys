<!--
  Past conversations, newest first, each with the command that continues it.
  What was said is neither read into the list nor shown.
-->
<script lang="ts">
  import { Button, Card, Chip, CopyButton, ErrorState, LoadingRows, Page, Row, Section, Segmented } from "@/design-system";
  import { compact, count, dateTime, relativeTime } from "@/lib/format";
  import { projectName } from "@/lib/project-name";
  import type { ShellKind } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { useEnvironments, useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";

  const environments = useEnvironments();
  const projects = useProjects();
  const env = $derived(environments.data?.find((item) => item.id === session.environment));
  const windows = $derived(env?.os === "windows");
  let chosen = $state<ShellKind>("powershell");
  const shell = $derived<ShellKind>(windows ? chosen : "posix");

  const STEP = 50;
  let limit = $state(STEP);
  const list = useCommand("conversations_list", () => ({ environment: session.environment, shell, limit }), {
    enabled: () => env !== undefined,
    keepPrevious: true,
  });

  const size = new Intl.NumberFormat(undefined, { style: "unit", unit: "kilobyte", maximumFractionDigits: 0 });
  const kilobytes = (bytes: number) => (bytes < 1_000_000 ? size.format(Math.max(1, bytes / 1000)) : `${compact(bytes / 1_000_000)} MB`);
  const when = (ms: number) => new Date(ms).toISOString();
  const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
</script>

<Page title="Conversations" description="Copy a command and paste it into a terminal to carry on a conversation. What was said is not shown.">
  {#snippet toolbar()}
    {#if windows}
      <span class="text-fg-muted text-xs" aria-hidden="true">Commands for</span>
      <Segmented
        label="Terminal to paste into"
        value={chosen}
        options={[
          { value: "powershell", label: "PowerShell" },
          { value: "cmd", label: "Command Prompt" },
        ]}
        onchange={(next) => (chosen = next)}
      />
    {/if}
  {/snippet}

  {#if list.isPending}
    <LoadingRows rows={4} label="Looking for conversations" />
  {:else if list.error}
    <ErrorState message={list.error.message} detail={list.error.detail} onretry={() => list.refetch()} />
  {:else if list.data && list.data.items.length === 0 && list.data.unreadable === 0}
    <Card class="flex flex-col items-center gap-3 py-12 text-center">
      <h2 class="text-fg font-medium">No conversations yet</h2>
      <p class="text-fg-muted max-w-[52ch] text-xs">Conversations appear here after you use Claude Code in this environment. It deletes old ones after a while.</p>
      <Button variant="outline" href={router.href("launch")}>Build a command to start one</Button>
    </Card>
  {:else if list.data}
    {#if list.data.unreadable > 0}
      <p class="px-row-x" role="alert">
        <Chip tone="warning" class="items-baseline whitespace-normal">
          <span class="min-w-0">
            <span class="font-medium">Some conversations could not be read.</span>
            {list.data.unreadable === 1 ? "One folder or file" : `${count(list.data.unreadable)} folders or files`} under Claude Code's projects folder could not be opened, so this list may be incomplete.
            Check that your user account can read them.
          </span>
        </Chip>
      </p>
    {/if}
    <Section
      title="Recent"
      count={list.data.total}
      description={list.data.total > list.data.items.length ? `${count(list.data.items.length)} of ${count(list.data.total)} shown` : undefined}
    >
      {#each list.data.items as item (item.id)}
        {const name = $derived(item.project ? (projectName(item.project, projects.data) ?? folderName(item.project)) : "Folder not known")}
        {#snippet used()}
          {#if item.lastUsedMs}<span title={dateTime(when(item.lastUsedMs))}>{relativeTime(when(item.lastUsedMs))}</span>{/if}
        {/snippet}
        <Row title={name} titleAside={used}>
          {#snippet meta()}
            <!-- The row's second line, drawn up to where a description stands. -->
            <span class="text-fg-muted -mt-0.75 text-xs wrap-anywhere">
              {item.model ?? "model not known"}{#if item.project}&nbsp;· <code>{item.project}</code>{/if}
            </span>
          {/snippet}
          {#snippet details()}
            <div class="flex flex-col gap-1.5">
              {#if item.resume}<code class="text-fg text-xs break-all">{item.resume}</code>{/if}
              <p class="text-fg-muted text-xs">Saved conversation: {kilobytes(item.sizeBytes)}.</p>
            </div>
          {/snippet}
          {#snippet control()}
            {#if item.resume}
              <CopyButton text={item.resume} label="Copy command" variant="outline" />
            {:else}
              <span class="text-fg-muted text-xs">No command: the folder could not be read.</span>
            {/if}
          {/snippet}
        </Row>
      {/each}
    </Section>
    {#if list.data.total > list.data.items.length}
      <!-- Stays focusable while the next ones are read, so that the focus is not lost. -->
      <div class="px-row-x">
        <Button variant="outline" aria-disabled={list.isFetching} class="aria-disabled:opacity-50" onclick={() => !list.isFetching && (limit += STEP)}>Show more</Button>
      </div>
    {/if}
  {/if}
</Page>
