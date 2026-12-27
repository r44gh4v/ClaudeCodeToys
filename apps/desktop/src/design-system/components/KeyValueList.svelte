<script lang="ts">
  import Eye from "@lucide/svelte/icons/eye";
  import EyeOff from "@lucide/svelte/icons/eye-off";
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import { Button } from "../vendor/ui/button";
  import { Input } from "../vendor/ui/input";

  interface Props {
    entries: Record<string, string>;
    /** Called with the complete new map. Returns false, or resolves to it, when the map was not saved. */
    onchange: (entries: Record<string, string>) => unknown;
    /** True while a new pair is typed and not yet added. */
    pending?: boolean;
    /** Accessible name, e.g. "Environment variables". */
    label: string;
    /** Keys whose values are credentials: masked until revealed. */
    secretKeys?: readonly string[];
    keyPlaceholder?: string;
    valuePlaceholder?: string;
    disabled?: boolean;
    empty?: string;
  }

  let {
    entries,
    onchange,
    label,
    secretKeys = [],
    keyPlaceholder = "NAME",
    valuePlaceholder = "value",
    disabled = false,
    empty = "Nothing set.",
    pending = $bindable(false),
  }: Props = $props();

  let newKey = $state("");
  let newValue = $state("");
  let revealed = $state<Record<string, boolean>>({});

  const keys = $derived(Object.keys(entries));

  // Enter adds the pair. It must not reach a form around this control.
  function addOnEnter(event: KeyboardEvent) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    if (newKey.trim()) void add();
  }

  $effect(() => {
    pending = newKey.trim() !== "" || newValue !== "";
  });

  // The boxes keep what was typed until the new map has been accepted.
  async function add() {
    const typed = { key: newKey, value: newValue };
    const key = typed.key.trim();
    if (!key) return;
    if ((await onchange({ ...entries, [key]: typed.value })) === false) return;
    if (newKey === typed.key && newValue === typed.value) {
      newKey = "";
      newValue = "";
    }
  }

  async function changeValue(key: string, input: HTMLInputElement) {
    if ((await onchange({ ...entries, [key]: input.value })) === false) input.value = entries[key] ?? "";
  }

  function remove(key: string) {
    const next = { ...entries };
    delete next[key];
    void onchange(next);
  }
</script>

<div class="flex flex-col gap-2">
  {#if keys.length === 0}
    <p class="text-fg-subtle">{empty}</p>
  {:else}
    <ul aria-label={label} class="flex flex-col gap-1.5">
      {#each keys as key (key)}
        {const secret = $derived(secretKeys.includes(key))}
        <li class="flex items-center gap-2">
          <code class="text-fg bg-sunken rounded-control flex h-8 w-2/5 min-w-0 items-center truncate px-2.5 text-xs" title={key}>{key}</code>
          <Input
            type={secret && !revealed[key] ? "password" : "text"}
            value={entries[key]}
            {disabled}
            aria-label={`Value of ${key}`}
            autocomplete="off"
            spellcheck={false}
            class="flex-1 font-mono text-xs"
            onchange={(event) => void changeValue(key, event.currentTarget as HTMLInputElement)}
          />
          {#if secret}
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={revealed[key] ? `Hide value of ${key}` : `Show value of ${key}`}
              aria-pressed={revealed[key] ?? false}
              onclick={() => (revealed = { ...revealed, [key]: !revealed[key] })}
            >
              {#if revealed[key]}<EyeOff />{:else}<Eye />{/if}
            </Button>
          {/if}
          {#if !disabled}
            <Button variant="ghost" size="icon-sm" aria-label={`Remove ${key}`} onclick={() => remove(key)}><X /></Button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if !disabled}
    <!-- Not a form: this control is used inside forms, and a form inside a
         form is dropped by the browser, so its button would submit the outer one. -->
    <div class="flex gap-2" role="group" aria-label="Add an entry">
      <Input bind:value={newKey} placeholder={keyPlaceholder} aria-label="New name" onkeydown={addOnEnter} spellcheck={false} class="w-2/5 font-mono text-xs" />
      <Input bind:value={newValue} placeholder={valuePlaceholder} aria-label="New value" onkeydown={addOnEnter} spellcheck={false} autocomplete="off" class="flex-1 font-mono text-xs" />
      <Button type="button" variant="outline" disabled={!newKey.trim()} onclick={() => void add()}><Plus /> Add</Button>
    </div>
  {/if}
</div>
