<!--
  Past conversations, newest first, each with the command that continues it.
  What was said is neither read into the list nor shown.
-->
<script lang="ts">
  import MessagesSquare from "@lucide/svelte/icons/messages-square";
  import { Button, CopyButton, EmptyState, ErrorState, LoadingRows, Notice, Page, Row, Section, Segmented } from "@/design-system";
  import { compact, count, dateTime, relativeTime } from "@/lib/format";
  import type { ShellKind } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { useEnvironments } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";

  const environments = useEnvironments();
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

<Page
  title="Conversations"
  description="Your recent Claude Code conversations. Copy a command and paste it into a terminal to carry one on. What was said is not shown here."
>
  {#snippet toolbar()}
    {#if windows}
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
    <div class="bg-surface rounded-surface border-[length:var(--border-w)]">
      <EmptyState
        icon={MessagesSquare}
        title="No conversations yet"
        description="Conversations appear here after you use Claude Code in this environment. It deletes old ones after a while."
      />
    </div>
  {:else if list.data}
    {#if list.data.unreadable > 0}
      <Notice tone="warning" title="Some conversations could not be read">
        {list.data.unreadable === 1 ? "One folder or file" : `${count(list.data.unreadable)} folders or files`} under Claude Code's projects folder could not be opened, so this list may be incomplete.
        Check that your user account can read them.
      </Notice>
    {/if}
    <Section title="Recent" description={`${count(list.data.items.length)} of ${count(list.data.total)} shown, the latest first.`}>
      {#each list.data.items as item (item.id)}
        {const name = $derived(item.project ? folderName(item.project) : "Folder not known")}
        <Row title={name}>
          {#snippet meta()}
            {#if item.project}<code class="text-fg-muted text-xs break-all">{item.project}</code>{/if}
            {#if item.lastUsedMs}<span class="text-fg-subtle text-xs" title={dateTime(when(item.lastUsedMs))}>{relativeTime(when(item.lastUsedMs))}</span>{/if}
            <span class="text-fg-subtle text-xs">{item.model ?? "model not known"}</span>
            <span class="text-fg-subtle text-xs">{kilobytes(item.sizeBytes)}</span>
            {#if item.resume}<code class="text-fg-muted block text-xs break-all">{item.resume}</code>{/if}
          {/snippet}
          {#snippet control()}
            {#if item.resume}
              <CopyButton text={item.resume} label="Copy command" />
            {:else}
              <span class="text-fg-subtle text-xs">No command: the folder could not be read.</span>
            {/if}
          {/snippet}
        </Row>
      {/each}
    </Section>
    {#if list.data.total > list.data.items.length}
      <div><Button variant="outline" size="sm" disabled={list.isFetching} onclick={() => (limit += STEP)}>Show more</Button></div>
    {/if}
  {/if}
</Page>
