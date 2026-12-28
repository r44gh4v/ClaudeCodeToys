<!--
  Edits a configuration file as text. Saving always goes through the
  review dialog, so the exact diff is seen before anything is written.
-->
<script lang="ts">
  import { tick } from "svelte";
  import ChangedOnDisk from "@/components/ChangedOnDisk.svelte";
  import { Button, ErrorState, Notice, Textarea } from "@/design-system";
  import type { FileRef } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";
  import { drafts, sameText } from "@/stores/drafts.svelte";

  interface Props {
    file: FileRef;
    /** Which part of the app is editing, recorded in history. */
    feature: string;
    /** Summary recorded in history, e.g. "Edited user settings as text". */
    summary: string;
    /** Text offered when the file does not exist yet. */
    template?: string;
    rows?: number;
    /** The user has already agreed to see the credentials in this file. */
    revealed?: boolean;
    /** The user is about to save their text: whoever decides whether this editor is shown keeps it. */
    onsave?: () => void;
  }

  let { file, feature, summary, template = "", rows = 22, revealed = false, onsave }: Props = $props();

  const loaded = useCommand("config_read", () => file);

  const key = $derived(`${file.environment}:${file.path}`);
  const saved = $derived(loaded.data?.exists ? loaded.data.text : "");
  const original = $derived(loaded.data?.exists ? loaded.data.text : template);
  const draft = $derived(drafts.get(key));
  const text = $derived(draft?.text ?? original);
  const dirty = $derived(draft !== undefined && !sameText(draft.text, saved));
  const changed = $derived(dirty && draft !== undefined && !sameText(draft.base, saved));

  // Text that now matches the file, saved by another program perhaps, is not unsaved.
  $effect(() => {
    if (loaded.data?.exists && draft && sameText(draft.text, saved)) drafts.delete(key);
  });

  // A file holding credentials is put on screen only when asked for, or while it holds
  // what the user typed and saved here, which they have seen.
  let asked = $state<string | null>(null);
  let written = $state<{ key: string; text: string } | null>(null);
  const ownText = $derived(written?.key === key && sameText(saved, written.text));
  const concealed = $derived(!revealed && asked !== key && !ownText && loaded.data?.holdsCredentials === true);

  let textBox = $state<HTMLTextAreaElement | null>(null);
  async function reveal() {
    asked = key;
    // The button is gone, so the focus moves to what it brought up.
    await tick();
    textBox?.focus();
  }

  async function save() {
    if (!loaded.data || !draft || changed) return;
    const target = key;
    const sent = draft.text;
    // Before the save: the new contents can be read back before it has returned.
    written = { key: target, text: sent };
    onsave?.();
    const applied = await changes.apply(
      { file: loaded.data.file, baseRevision: loaded.data.revision ?? null, change: { kind: "replaceText", text: sent } },
      { feature, summary, review: true },
    );
    if (applied) drafts.saved(target, sent);
  }
</script>

{#if loaded.isPending}
  <p class="text-fg-muted" aria-busy="true">Reading the file…</p>
{:else if loaded.error}
  <ErrorState message={loaded.error.message} detail={loaded.error.detail} onretry={() => loaded.refetch()} />
{:else if concealed}
  <Notice tone="warning" title="This file holds credentials">
    It is shown exactly as it is written, so they would be on screen. Check that no one else can see your screen first.
    {#snippet actions()}
      <Button variant="outline" size="sm" onclick={reveal}>Show the file, including credentials</Button>
    {/snippet}
  </Notice>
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
    {#if changed}
      <ChangedOnDisk current={saved} onkeep={() => drafts.rebase(key, saved)} onreload={() => drafts.delete(key)} />
    {/if}
    <Textarea
      bind:ref={textBox}
      aria-label={`Contents of ${loaded.data.file.path}`}
      class="font-mono text-xs leading-5"
      {rows}
      spellcheck={false}
      value={text}
      readonly={!loaded.data.writable}
      oninput={(event) => drafts.set(key, (event.currentTarget as HTMLTextAreaElement).value, saved, `the text of ${file.path}`)}
    />
    <div class="flex items-center gap-2">
      <code class="text-fg-subtle min-w-0 flex-1 truncate text-xs" title={loaded.data.file.path}>{loaded.data.file.path}</code>
      {#if loaded.data.writable}
        <Button variant="ghost" size="sm" disabled={!dirty} onclick={() => drafts.delete(key)}>Discard changes</Button>
        <Button size="sm" disabled={!dirty || changed || changes.busy} onclick={save}>Review and save</Button>
      {/if}
    </div>
  </div>
{/if}
