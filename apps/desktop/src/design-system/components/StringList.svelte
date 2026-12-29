<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";
  import { Button } from "../vendor/ui/button";
  import { Input } from "../vendor/ui/input";

  interface Props {
    items: readonly string[];
    /** Called with the complete new list. Returns false, or resolves to it, when the list was not saved. */
    onchange: (items: string[]) => unknown;
    /** True while something is typed and not yet added. */
    pending?: boolean;
    /** Accessible name, e.g. "Allow rules". */
    label: string;
    placeholder?: string;
    /** Render entries in the monospace face. */
    mono?: boolean;
    disabled?: boolean;
    /** Text shown when the list is empty. */
    empty?: string;
    /** Extra content per entry, such as an explanation. */
    detail?: Snippet<[string]>;
    /** An entry in plain words. Where there are some, the entry itself stands below them, muted. */
    words?: (item: string) => string | undefined;
  }

  let { items, onchange, label, placeholder = "Add an entry", mono = false, disabled = false, empty = "Nothing here yet.", detail, words, pending = $bindable(false) }: Props = $props();
  let draft = $state("");

  $effect(() => {
    pending = draft.trim() !== "";
  });

  // The box keeps what was typed until the new list has been accepted.
  async function add() {
    const typed = draft;
    const value = typed.trim();
    if (!value) return;
    if (!items.includes(value) && (await onchange([...items, value])) === false) return;
    if (draft === typed) draft = "";
  }
</script>

<div class="flex flex-col gap-2">
  {#if items.length === 0}
    <p class="text-fg-subtle">{empty}</p>
  {:else}
    <ul aria-label={label} class="bg-surface rounded-control border-[length:var(--border-w)] [--row-x:calc(var(--spacing)*3)]" data-rows>
      <!-- A file can hold the same entry twice, so the place is part of the key. -->
      {#each items as item, index (`${index} ${item}`)}
        <li class="flex items-start gap-2 py-1.5 pr-1.5 pl-3">
          <div class="min-w-0 flex-1 py-0.5">
            {const said = $derived(words?.(item))}
            {#if said}<div class="text-fg break-words">{said}</div>{/if}
            <div class={cn("break-words", said ? "text-fg-subtle" : "text-fg", mono && "font-mono text-xs leading-5")}>{item}</div>
            {#if detail}<div class="text-fg-muted mt-0.5 text-xs">{@render detail(item)}</div>{/if}
          </div>
          {#if !disabled}
            <Button variant="ghost" size="icon-sm" aria-label={`Remove ${item}`} onclick={() => void onchange(items.filter((_, other) => other !== index))}>
              <X />
            </Button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if !disabled}
    <form
      class="flex gap-2"
      onsubmit={(event) => {
        event.preventDefault();
        void add();
      }}
    >
      <Input bind:value={draft} {placeholder} aria-label={`Add to ${label}`} class={cn("flex-1", mono && "font-mono text-xs")} />
      <Button type="submit" variant="outline" disabled={!draft.trim()}>
        <Plus /> Add
      </Button>
    </form>
  {/if}
</div>
