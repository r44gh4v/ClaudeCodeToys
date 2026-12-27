<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import type { Snippet } from "svelte";
  import { cn } from "@/lib/cn";
  import { Button } from "../vendor/ui/button";
  import { Input } from "../vendor/ui/input";

  interface Props {
    items: readonly string[];
    /** Called with the complete new list. */
    onchange: (items: string[]) => void;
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
  }

  let { items, onchange, label, placeholder = "Add an entry", mono = false, disabled = false, empty = "Nothing here yet.", detail }: Props = $props();
  let draft = $state("");

  function add() {
    const value = draft.trim();
    if (!value) return;
    if (!items.includes(value)) onchange([...items, value]);
    draft = "";
  }
</script>

<div class="flex flex-col gap-2">
  {#if items.length === 0}
    <p class="text-fg-subtle">{empty}</p>
  {:else}
    <ul aria-label={label} class="divide-line-subtle rounded-control divide-y border">
      {#each items as item (item)}
        <li class="flex items-start gap-2 py-1.5 pr-1.5 pl-3">
          <div class="min-w-0 flex-1 py-0.5">
            <div class={cn("text-fg break-words", mono && "font-mono text-xs leading-5")}>{item}</div>
            {#if detail}<div class="text-fg-muted mt-0.5 text-xs">{@render detail(item)}</div>{/if}
          </div>
          {#if !disabled}
            <Button variant="ghost" size="icon-sm" aria-label={`Remove ${item}`} onclick={() => onchange(items.filter((other) => other !== item))}>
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
        add();
      }}
    >
      <Input bind:value={draft} {placeholder} aria-label={`Add to ${label}`} class={cn("flex-1", mono && "font-mono text-xs")} />
      <Button type="submit" variant="outline" disabled={!draft.trim()}>
        <Plus /> Add
      </Button>
    </form>
  {/if}
</div>
