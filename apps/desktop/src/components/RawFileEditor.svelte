<!--
  Edits a configuration file as text. Saving always goes through the
  review dialog, so the exact diff is seen before anything is written.
-->
<script lang="ts">
  import Lock from "@lucide/svelte/icons/lock";
  import { tick } from "svelte";
  import ChangedOnDisk from "@/components/ChangedOnDisk.svelte";
  import { Button, Chip, ErrorState, Notice, Textarea } from "@/design-system";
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
    /** The page has already said that the file is read only. */
    readOnlySaid?: boolean;
    /** The user has already agreed to see the credentials in this file. */
    revealed?: boolean;
    /** The user is about to save their text: whoever decides whether this editor is shown keeps it. */
    onsave?: () => void;
    /** Rises each time the user asks to be taken to the text. */
    goTo?: number;
  }

  let { file, feature, summary, template = "", rows = 22, readOnlySaid = false, revealed = false, onsave, goTo = 0 }: Props = $props();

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
  // The text box may arrive after the request: the file is read first.
  $effect(() => {
    if (goTo > 0) textBox?.focus();
  });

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
      { feature, summary, review: true, keepsText: true },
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
      <p class="px-row-x text-xs" role="alert">
        <Chip tone="warning">This file has comments or trailing commas</Chip>
        <span class="text-fg-muted block">Claude Code requires strict JSON and may reject it.</span>
      </p>
    {/if}
    <!-- Neither stops anything, so both are a quiet line. -->
    {#if !loaded.data.writable && !readOnlySaid}
      <p class="text-fg-muted px-row-x flex items-start gap-2 text-xs" role="status">
        <Lock class="text-fg-subtle size-icon-sm mt-0.5 shrink-0" aria-hidden="true" />
        Read only. {loaded.data.readOnlyReason ?? "This file cannot be changed here."}
      </p>
    {:else if loaded.data.writable && !loaded.data.exists}
      <p class="text-fg-muted px-row-x text-xs" role="status">This file does not exist yet. It is created when you save.</p>
    {/if}
    {#if changed}
      <ChangedOnDisk current={saved} onkeep={() => drafts.rebase(key, saved)} onreload={() => drafts.delete(key)} />
    {/if}
    <Textarea
      bind:ref={textBox}
      aria-label={`Contents of ${loaded.data.file.path}`}
      class="read-only:bg-sunken! font-mono text-xs leading-5"
      {rows}
      spellcheck={false}
      value={text}
      readonly={!loaded.data.writable}
      oninput={(event) => drafts.set(key, (event.currentTarget as HTMLTextAreaElement).value, saved, `the text of ${file.path}`)}
    />
    <div class="flex flex-wrap items-center justify-end gap-2">
      <code class="text-fg-subtle px-row-x min-w-48 flex-1 text-xs wrap-anywhere">{loaded.data.file.path}</code>
      {#if loaded.data.writable}
        <Button variant="ghost" disabled={!dirty} onclick={() => drafts.delete(key)}>Discard changes</Button>
        <Button disabled={!dirty || changed || changes.busy} onclick={save}>Review and save</Button>
      {/if}
    </div>
  </div>
{/if}
