<!--
  A choice among the usual values of a setting that also takes any other: the
  last entry of the list turns the control into a text field. The stored value
  is what shows, so a refused or cancelled change needs no undoing here.
-->
<script lang="ts">
  import { tick } from "svelte";
  import { Input, Select, SelectContent, SelectItem, SelectTrigger } from "@/design-system";
  import type { AcceptedValue, JsonValue } from "@/lib/ipc";
  import { valueWords } from "./describe";

  interface Props {
    options: readonly AcceptedValue[];
    /** What this place holds. */
    value: string | undefined;
    /** What the closed control says when this place holds nothing. */
    fallback: string;
    /** The entry that takes the value out. */
    none: string;
    /** Accessible name for the control. */
    label: string;
    disabled?: boolean;
    onchange: (value: JsonValue | undefined) => unknown;
  }

  let { options, value, fallback, none, label, disabled = false, onchange }: Props = $props();

  const id = $props.id();

  const UNSET = "\u0000unset";
  const OTHER = "\u0000other";

  const listed = $derived(options.some((option) => option.value === value));
  const said = $derived(value === undefined ? fallback : listed ? valueWords(value, options) : value);

  let typing = $state(false);
  let field = $state<HTMLInputElement | null>(null);
  let trigger = $state<HTMLElement | null>(null);

  async function choose(next: string) {
    if (next !== OTHER) return void onchange(next === UNSET ? undefined : next);
    typing = true;
    await tick();
    field?.select();
    field?.focus();
  }

  /** Back to the list, offering what was typed. `null` leaves the value as it was. */
  async function done(text: string | null, refocus: boolean) {
    if (!typing) return;
    typing = false;
    const next = text?.trim();
    if (next !== undefined && next !== (value ?? "")) void onchange(next === "" ? undefined : next);
    if (!refocus) return;
    await tick();
    trigger?.focus();
  }

  function keys(event: KeyboardEvent) {
    if (event.key !== "Enter" && event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    void done(event.key === "Enter" ? (event.currentTarget as HTMLInputElement).value : null, true);
  }
</script>

{#if typing}
  <div class="flex w-field flex-col gap-1">
    <Input
      bind:ref={field}
      type="text"
      aria-label={label}
      aria-describedby={`${id}-keys`}
      spellcheck={false}
      autocomplete="off"
      placeholder={fallback}
      value={value ?? ""}
      {disabled}
      onkeydown={keys}
      onblur={(event) => void done((event.currentTarget as HTMLInputElement).value, false)}
    />
    <p id={`${id}-keys`} class="text-fg-muted text-caption">Press Enter to save, Esc to cancel.</p>
  </div>
{:else}
  <Select type="single" bind:value={() => value ?? UNSET, (next) => void choose(next)} {disabled}>
    <SelectTrigger bind:ref={trigger} aria-label={label} class="w-field">
      <span class={value === undefined ? "text-fg-subtle truncate" : "truncate"}>{said}</span>
    </SelectTrigger>
    <SelectContent class="max-w-96">
      <SelectItem value={UNSET} label={none}>{none}</SelectItem>
      {#each options as option (option.value)}
        <SelectItem value={option.value} label={valueWords(option.value, options)}>{valueWords(option.value, options)}</SelectItem>
      {/each}
      {#if value !== undefined && !listed}
        <SelectItem {value} label={value}>{value} <span class="text-fg-subtle text-xs">(not a listed value)</span></SelectItem>
      {/if}
      <SelectItem value={OTHER} label="Other value">Other value…</SelectItem>
    </SelectContent>
  </Select>
{/if}
