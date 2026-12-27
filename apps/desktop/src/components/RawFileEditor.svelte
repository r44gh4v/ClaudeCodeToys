<!--
  Edits a configuration file as text. Saving always goes through the
  review dialog, so the exact diff is seen before anything is written.
-->
<script lang="ts">
  import { Button, ErrorState, Notice, Textarea } from "@/design-system";
  import type { FileRef } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";

  interface Props {
    file: FileRef;
    /** Which part of the app is editing, recorded in history. */
    feature: string;
    /** Summary recorded in history, e.g. "Edited user settings as text". */
    summary: string;
    /** Text offered when the file does not exist yet. */
    template?: string;
    rows?: number;
  }

  let { file, feature, summary, template = "", rows = 22 }: Props = $props();

  const loaded = useCommand("config_read", () => file);

  let draft = $state<string | null>(null);
  // A different file, or fresh content after saving, drops the draft.
  $effect(() => {
    void file.path;
    void loaded.data?.revision;
    draft = null;
  });

  const original = $derived(loaded.data?.exists ? loaded.data.text : template);
  const text = $derived(draft ?? original);
  const dirty = $derived(draft !== null && draft !== (loaded.data?.exists ? loaded.data.text : ""));

  async function save() {
    if (!loaded.data || draft === null) return;
    const saved = await changes.apply(
      { file: loaded.data.file, baseRevision: loaded.data.revision ?? null, change: { kind: "replaceText", text: draft } },
      { feature, summary, review: true },
    );
    if (saved) draft = null;
  }
</script>

{#if loaded.isPending}
  <p class="text-fg-muted">Reading the file…</p>
{:else if loaded.error}
  <ErrorState message={loaded.error.message} detail={loaded.error.detail} onretry={() => loaded.refetch()} />
{:else if loaded.data}
  <div class="flex flex-col gap-3">
    {#if loaded.data.parseProblem}
      <Notice tone="danger" title="This file is not valid JSON">
        Line {loaded.data.parseProblem.line}, column {loaded.data.parseProblem.column}: {loaded.data.parseProblem.message}. Claude Code ignores the
        file until this is fixed.
      </Notice>
    {:else if loaded.data.lenient}
      <Notice tone="warning" title="This file has comments or trailing commas">Claude Code requires strict JSON and may reject it.</Notice>
    {/if}
    {#if !loaded.data.writable}
      <Notice tone="info" title="Read-only">{loaded.data.readOnlyReason ?? "This file cannot be changed here."}</Notice>
    {:else if !loaded.data.exists}
      <Notice tone="info">This file does not exist yet. It is created when you save.</Notice>
    {/if}
    <Textarea
      aria-label={`Contents of ${loaded.data.file.path}`}
      class="font-mono text-xs leading-5"
      {rows}
      spellcheck={false}
      value={text}
      readonly={!loaded.data.writable}
      oninput={(event) => (draft = (event.currentTarget as HTMLTextAreaElement).value)}
    />
    <div class="flex items-center gap-2">
      <code class="text-fg-subtle min-w-0 flex-1 truncate text-xs" title={loaded.data.file.path}>{loaded.data.file.path}</code>
      {#if loaded.data.writable}
        <Button variant="ghost" size="sm" disabled={!dirty} onclick={() => (draft = null)}>Discard changes</Button>
        <Button size="sm" disabled={!dirty || changes.busy} onclick={save}>Review and save</Button>
      {/if}
    </div>
  </div>
{/if}
