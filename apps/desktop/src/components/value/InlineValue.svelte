<!--
  The compact editor for simple values: a switch, a choice, a text field or
  a number field. `value` is what this place holds (undefined = not set
  here); `fallback` is what applies instead, shown as a hint. With `words`,
  listed values read as plain words and usual values are offered in a list
  that also takes another. `unset` is said where nothing is set and nothing
  is known to apply.
-->
<script lang="ts">
  import { Input, Select, SelectContent, SelectItem, SelectTrigger, Switch } from "@/design-system";
  import type { JsonValue, ValueSpec } from "@/lib/ipc";
  import { type EditorKind, valueWords } from "./describe";
  import SuggestSelect from "./SuggestSelect.svelte";

  interface Props {
    kind: EditorKind;
    spec: ValueSpec | null | undefined;
    value: JsonValue | undefined;
    /** The value in effect when this one is not set (inherited or default). */
    fallback?: JsonValue | undefined;
    /** Accessible name for the control. */
    label: string;
    disabled?: boolean;
    words?: boolean;
    unset?: string;
    /**
     * Called with the new value, or undefined to clear it. May return a
     * promise that settles when the save attempt is over. The change may be
     * refused or cancelled, so the control never keeps its own copy of the
     * value: it shows `value` again once the attempt has settled.
     */
    onchange: (value: JsonValue | undefined) => unknown;
  }

  let { kind, spec, value, fallback, label, disabled = false, words = false, unset, onchange }: Props = $props();

  const id = $props.id();
  const said = (option: string) => (words && spec?.accepted.some((accepted) => accepted.value === option) ? valueWords(option) : option);
  // Off would be a claim nothing supports.
  const unknownSwitch = $derived(unset !== undefined && value === undefined && fallback === undefined);
  const shown = $derived(value !== undefined ? value : fallback);
  const UNSET = "\u0000unset";

  const storedText = () => (typeof value === "string" ? value : value === undefined ? "" : String(value));
  const storedNumber = () => (typeof value === "number" ? String(value) : "");

  /** Offers the change, then puts what is actually stored back in the field. */
  async function commit(input: HTMLInputElement, next: JsonValue | undefined, stored: () => string) {
    try {
      await onchange(next);
    } finally {
      input.value = stored();
    }
  }

  function commitText(input: HTMLInputElement) {
    const trimmed = input.value.trim();
    if (trimmed === storedText()) {
      input.value = storedText();
      return;
    }
    void commit(input, trimmed === "" ? undefined : trimmed, storedText);
  }

  function commitNumber(input: HTMLInputElement) {
    const trimmed = input.value.trim();
    if (trimmed === "") {
      if (value !== undefined) void commit(input, undefined, storedNumber);
      return;
    }
    const parsed = Number(trimmed);
    if (!Number.isFinite(parsed) || parsed === value) {
      input.value = storedNumber();
      return;
    }
    void commit(input, spec?.valueType.type === "integer" ? Math.trunc(parsed) : parsed, storedNumber);
  }
</script>

{#if kind === "switch"}
  <!-- A word written just before the switch stands for its own On or Off. -->
  {#if unknownSwitch}<span class="text-fg-muted mr-0.75 text-xs" aria-hidden="true">{unset}</span>{/if}
  <Switch
    aria-label={label}
    aria-describedby={unknownSwitch ? `${id}-unset` : undefined}
    bind:checked={() => shown === true, (checked) => void onchange(checked)}
    {disabled}
  />
  {#if unknownSwitch}<span id={`${id}-unset`} class="sr-only">Not set, so Claude Code's default applies</span>{/if}
{:else if kind === "choice"}
  {const options = $derived(spec?.accepted ?? [])}
  {const current = $derived(typeof value === "string" ? value : UNSET)}
  {const none = $derived(unset ?? "Not set")}
  <Select
    type="single"
    bind:value={() => current, (next) => void onchange(next === UNSET ? undefined : next)}
    {disabled}
  >
    <SelectTrigger aria-label={label} class="w-field">
      {#if typeof value === "string"}
        <span class="truncate">{said(value)}</span>
      {:else}
        <span class="text-fg-subtle truncate">{typeof fallback === "string" ? said(fallback) : none}</span>
      {/if}
    </SelectTrigger>
    <SelectContent class="max-w-96">
      <SelectItem value={UNSET} label={none}>
        <span class="text-fg-muted">{none}</span>
      </SelectItem>
      {#each options as option (option.value)}
        <SelectItem value={option.value} label={said(option.value)}>
          <div class="min-w-0">
            <div>{said(option.value)}</div>
            {#if option.description}<div class="text-fg-subtle text-xs whitespace-normal">{option.description}</div>{/if}
          </div>
        </SelectItem>
      {/each}
      {#if typeof value === "string" && !options.some((option) => option.value === value)}
        <SelectItem {value} label={value}>{value} <span class="text-fg-subtle text-xs">(not a listed value)</span></SelectItem>
      {/if}
    </SelectContent>
  </Select>
{:else if kind === "number"}
  <Input
    type="number"
    inputmode="decimal"
    aria-label={label}
    class="w-field tabular-nums"
    value={typeof value === "number" ? value : ""}
    placeholder={typeof fallback === "number" ? String(fallback) : "Not set"}
    min={spec?.minimum ?? undefined}
    max={spec?.maximum ?? undefined}
    {disabled}
    onchange={(event) => commitNumber(event.currentTarget as HTMLInputElement)}
  />
{:else if words && spec && spec.accepted.length > 0}
  <SuggestSelect
    options={spec.accepted}
    value={typeof value === "string" ? value : undefined}
    fallback={typeof fallback === "string" && fallback !== "" ? said(fallback) : (unset ?? "Not set")}
    none={unset ?? "Not set"}
    {label}
    {disabled}
    {onchange}
  />
{:else}
  <Input
    type="text"
    aria-label={label}
    class="w-field"
    spellcheck={false}
    autocomplete="off"
    value={typeof value === "string" ? value : value === undefined ? "" : String(value)}
    placeholder={typeof fallback === "string" && fallback !== "" ? fallback : (spec?.placeholder ?? "Not set")}
    list={spec && spec.accepted.length > 0 ? `suggest-${label}` : undefined}
    {disabled}
    onchange={(event) => commitText(event.currentTarget as HTMLInputElement)}
  />
  {#if spec && spec.accepted.length > 0}
    <datalist id={`suggest-${label}`}>
      {#each spec.accepted as option (option.value)}<option value={option.value}></option>{/each}
    </datalist>
  {/if}
{/if}
