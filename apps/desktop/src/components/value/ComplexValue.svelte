<!--
  Editors for values that do not fit on a row: lists, maps and anything
  else as JSON. The JSON editor is the safe generic editor: whatever the
  registry does not understand can still be seen and changed exactly.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { Button, KeyValueList, StringList, Switch, Textarea } from "@/design-system";
  import type { JsonValue } from "@/lib/ipc";
  import ChangedOnDisk from "@/components/ChangedOnDisk.svelte";
  import { drafts, sameText } from "@/stores/drafts.svelte";
  import { type EditorKind, isPlainObject } from "./describe";

  interface Props {
    kind: EditorKind;
    value: JsonValue | undefined;
    label: string;
    disabled?: boolean;
    /** Keys (relative to this value) holding credentials. */
    secretKeys?: readonly string[];
    placeholder?: string;
    /** Known names for a map of names to text. */
    suggestions?: readonly { name: string; description: string }[];
    /** Names the file and setting, so typed text stays with the place it was typed for. */
    draftKey: string;
    /** Resolves to false when the value was not saved. */
    onchange: (value: JsonValue | undefined) => unknown;
  }

  let { kind, value, label, disabled = false, secretKeys = [], placeholder, suggestions, draftKey, onchange }: Props = $props();

  const list = $derived(Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : []);

  // Entries that are not text are not shown in the list, and stay where they were.
  function withOthers(items: string[]): JsonValue[] {
    const left = [...items];
    const kept = (Array.isArray(value) ? value : []).flatMap((member): JsonValue[] => {
      if (typeof member !== "string") return [member];
      return left[0] === member ? [left.shift()!] : [];
    });
    return [...kept, ...left];
  }
  const map = $derived(isPlainObject(value) ? value : {});
  // A list in a map of switches, such as the versions a plugin is on for.
  const textList = (member: JsonValue | undefined): string[] | null =>
    Array.isArray(member) && member.every((item) => typeof item === "string") ? (member as string[]) : null;
  const stringMap = $derived(Object.fromEntries(Object.entries(map).filter((entry): entry is [string, string] => typeof entry[1] === "string")));

  // JSON editor state: the text being edited and whether it parses.
  const pretty = (next: JsonValue | undefined) => (next === undefined ? "" : JSON.stringify(next, null, 2));
  const original = $derived(pretty(value));
  const draft = $derived(drafts.get(draftKey));
  const text = $derived(draft?.text ?? original);
  const parseError = $derived.by(() => {
    if (!draft || draft.text.trim() === "") return null;
    try {
      JSON.parse(draft.text);
      return null;
    } catch (error) {
      return error instanceof Error ? error.message : "Not valid JSON";
    }
  });
  const dirty = $derived(draft !== undefined && draft.text !== original);
  const changed = $derived(dirty && draft !== undefined && draft.base !== original);

  // Text that now matches what is stored is not unsaved.
  $effect(() => {
    if (draft && sameText(draft.text, original)) drafts.delete(draftKey);
  });

  async function saveJson() {
    if (!draft || parseError || changed) return;
    const target = draftKey;
    const sent = draft.text;
    const next = sent.trim() === "" ? undefined : (JSON.parse(sent) as JsonValue);
    // Cancelled, refused or in conflict: what was typed stays.
    if ((await onchange(next)) === false) return;
    if (drafts.get(target)?.text === sent) drafts.delete(target);
    else drafts.rebase(target, pretty(next));
  }

  // A pair or entry typed into the boxes but not added would be lost on leaving.
  let pending = $state(false);
  /** Counts discards: each one starts the boxes afresh, so nothing typed stays behind unguarded. */
  let discards = $state(0);
  onMount(() =>
    drafts.guard({
      dirty: () => pending,
      label: () => `the new entry in "${label}"`,
      discard: () => {
        pending = false;
        discards += 1;
      },
    }),
  );
</script>

{#key discards}
{#if kind === "string-list"}
  <StringList
    items={list}
    {label}
    {disabled}
    mono
    {placeholder}
    bind:pending
    onchange={(items) => {
      const next = withOthers(items);
      return onchange(next.length === 0 ? undefined : next);
    }}
  />
{:else if kind === "string-map"}
  <!--
    Where one row has the button that shows a credential, the others keep its
    room, so that all the value fields and remove buttons stand in one line.
  -->
  <div
    class={secretKeys.length > 0
      ? "[&_li>input+button[aria-label^=Remove]]:ml-[calc(var(--size-control-sm)+var(--spacing)*2)] [&_li>input:last-child]:mr-[calc(var(--size-control-sm)+var(--spacing)*2)]"
      : undefined}
  >
    <KeyValueList
      {suggestions}
      entries={stringMap}
      {label}
      {disabled}
      {secretKeys}
      bind:pending
      onchange={(entries) => {
        // Members that are not plain strings are kept exactly as they were.
        const untouched = Object.fromEntries(Object.entries(map).filter(([, member]) => typeof member !== "string"));
        const next = { ...untouched, ...entries };
        return onchange(Object.keys(next).length === 0 ? undefined : next);
      }}
    />
  </div>
{:else if kind === "boolean-map"}
  {const keys = $derived(Object.keys(map))}
  {#if keys.length === 0}
    <p class="text-fg-subtle">Nothing set.</p>
  {:else}
    <ul aria-label={label} class="divide-line-subtle rounded-control divide-y border">
      {#each keys as key (key)}
        <li class="flex items-center gap-3 px-3 py-2">
          <code class="text-fg min-w-0 flex-1 truncate text-xs">{key}</code>
          {#if typeof map[key] === "boolean"}
            <Switch size="sm" aria-label={key} bind:checked={() => map[key] === true, (checked) => void onchange({ ...map, [key]: checked })} {disabled} />
          {:else if textList(map[key])}
            {const listed = $derived(textList(map[key]) ?? [])}
            <span class="text-fg-muted text-xs break-all">{listed.length > 0 ? `On, for: ${listed.join(", ")}` : "On, with an empty list"}</span>
          {:else}
            <span class="text-fg-subtle text-xs">custom value</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{:else}
  <div class="flex flex-col gap-2">
    <Textarea autocomplete="off"
      aria-label={`${label} as JSON`}
      class="min-h-28 font-mono text-xs"
      spellcheck={false}
      value={text}
      {disabled}
      placeholder={placeholder ?? "Not set. Enter a JSON value."}
      oninput={(event) => drafts.set(draftKey, (event.currentTarget as HTMLTextAreaElement).value, original, `the value of "${label}"`)}
      aria-invalid={parseError ? true : undefined}
    />
    {#if changed}
      <ChangedOnDisk current={original} onkeep={() => drafts.rebase(draftKey, original)} onreload={() => drafts.delete(draftKey)} />
    {/if}
    {#if parseError}<p class="text-danger-fg text-xs" role="alert">Not valid JSON: {parseError}</p>{/if}
    {#if !disabled}
      <div class="flex justify-end gap-2">
        <Button variant="ghost" size="sm" disabled={!dirty} onclick={() => drafts.delete(draftKey)}>Discard</Button>
        <Button size="sm" disabled={!dirty || changed || parseError !== null} onclick={saveJson}>Save value</Button>
      </div>
    {/if}
  </div>
{/if}
{/key}
