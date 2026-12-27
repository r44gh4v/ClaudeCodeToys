<!--
  Editors for values that do not fit on a row: lists, maps and anything
  else as JSON. The JSON editor is the safe generic editor: whatever the
  registry does not understand can still be seen and changed exactly.
-->
<script lang="ts">
  import { Button, KeyValueList, StringList, Switch, Textarea } from "@/design-system";
  import type { JsonValue } from "@/lib/ipc";
  import { type EditorKind, isPlainObject } from "./describe";

  interface Props {
    kind: EditorKind;
    value: JsonValue | undefined;
    label: string;
    disabled?: boolean;
    /** Keys (relative to this value) holding credentials. */
    secretKeys?: readonly string[];
    placeholder?: string;
    onchange: (value: JsonValue | undefined) => void;
  }

  let { kind, value, label, disabled = false, secretKeys = [], placeholder, onchange }: Props = $props();

  const list = $derived(Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : []);
  const map = $derived(isPlainObject(value) ? value : {});
  const stringMap = $derived(Object.fromEntries(Object.entries(map).filter((entry): entry is [string, string] => typeof entry[1] === "string")));

  // JSON editor state: the text being edited and whether it parses.
  const original = $derived(value === undefined ? "" : JSON.stringify(value, null, 2));
  let draft = $state<string | null>(null);
  const text = $derived(draft ?? original);
  const parseError = $derived.by(() => {
    if (draft === null || draft.trim() === "") return null;
    try {
      JSON.parse(draft);
      return null;
    } catch (error) {
      return error instanceof Error ? error.message : "Not valid JSON";
    }
  });
  const dirty = $derived(draft !== null && draft !== original);

  function saveJson() {
    if (draft === null || parseError) return;
    onchange(draft.trim() === "" ? undefined : (JSON.parse(draft) as JsonValue));
    draft = null;
  }
</script>

{#if kind === "string-list"}
  <StringList items={list} {label} {disabled} mono {placeholder} onchange={(items) => onchange(items.length === 0 ? undefined : items)} />
{:else if kind === "string-map"}
  <KeyValueList
    entries={stringMap}
    {label}
    {disabled}
    {secretKeys}
    onchange={(entries) => {
      // Members that are not plain strings are kept exactly as they were.
      const untouched = Object.fromEntries(Object.entries(map).filter(([, member]) => typeof member !== "string"));
      const next = { ...untouched, ...entries };
      onchange(Object.keys(next).length === 0 ? undefined : next);
    }}
  />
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
          {:else}
            <span class="text-fg-subtle text-xs">custom value</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{:else}
  <div class="flex flex-col gap-2">
    <Textarea
      aria-label={`${label} as JSON`}
      class="min-h-28 font-mono text-xs"
      spellcheck={false}
      value={text}
      {disabled}
      placeholder={placeholder ?? "Not set. Enter a JSON value."}
      oninput={(event) => (draft = (event.currentTarget as HTMLTextAreaElement).value)}
      aria-invalid={parseError ? true : undefined}
    />
    {#if parseError}<p class="text-danger-fg text-xs" role="alert">Not valid JSON: {parseError}</p>{/if}
    {#if !disabled}
      <div class="flex justify-end gap-2">
        <Button variant="ghost" size="sm" disabled={!dirty} onclick={() => (draft = null)}>Discard</Button>
        <Button size="sm" disabled={!dirty || parseError !== null} onclick={saveJson}>Save value</Button>
      </div>
    {/if}
  </div>
{/if}
