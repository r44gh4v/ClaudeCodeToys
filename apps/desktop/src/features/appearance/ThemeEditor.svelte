<!--
  Edits the values of one user theme. Colours come first, with a colour
  picker beside each value; shape, type and motion are further down. The
  preview follows every keystroke; nothing is kept until Save, where the
  backend checks every value again.
-->
<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { untrack } from "svelte";
  import { toast } from "svelte-sonner";
  import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    Button,
    Collapsible,
    CollapsibleContent,
    CollapsibleTrigger,
    Input,
    Label,
    Notice,
    Page,
    Row,
    Section,
    Segmented,
  } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { parseColour, pickerValue, withAlphaOf } from "@/lib/colour";
  import { BackendError, type ThemeMode, type ThemeToken, type UserTheme, backend } from "@/lib/ipc";
  import { appearance } from "@/themes/appearance.svelte";
  import { MINIMUM_CONTRAST, contrastWarnings } from "@/themes/contrast";
  import { USER_PREFIX } from "@/themes/user.svelte";
  import ThemePreview from "./ThemePreview.svelte";
  import { type Draft, draftOf, groupTokens, sameDraft, tokensOf } from "./editor";

  interface Props {
    theme: UserTheme;
    tokens: readonly ThemeToken[];
    onclose: () => void;
  }

  let { theme, tokens, onclose }: Props = $props();

  const themeId = $derived(`${USER_PREFIX}${theme.id}`);
  const inUse = $derived(appearance.settings.theme === themeId);
  const saved = $derived(draftOf(theme.tokens));
  let draft = $state<Draft>(untrack(() => draftOf(theme.tokens)));
  let description = $state(untrack(() => theme.description));
  let mode = $state<ThemeMode>(untrack(() => (theme.modes.includes(appearance.resolvedMode) ? appearance.resolvedMode : (theme.modes[0] ?? "light"))));
  const values = $derived(draft[mode] ?? {});
  const dirty = $derived(!sameDraft(draft, saved) || description.trim() !== theme.description);
  const warnings = $derived(contrastWarnings(values, mode));
  const groups = $derived(groupTokens(tokens));
  const colourGroups = $derived(groups.filter((group) => group.colours));
  const otherGroups = $derived(groups.filter((group) => !group.colours));
  let saving = $state(false);
  let leaving = $state(false);
  let moreOpen = $state(false);

  function set(name: string, value: string) {
    draft[mode] = { ...(draft[mode] ?? {}), [name]: value };
  }

  async function save() {
    saving = true;
    try {
      await backend.call("themes_save", { id: theme.id, name: theme.name, description: description.trim(), modes: theme.modes, tokens: tokensOf(draft, theme.modes) });
      await appearance.refreshUserThemes();
      toast.success(`Saved "${theme.name}"`, { description: inUse ? "The whole app uses it now." : "Choose it under Theme to use it." });
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "The theme could not be saved.");
    } finally {
      saving = false;
    }
  }

  function close() {
    if (dirty) leaving = true;
    else onclose();
  }

  const modeOptions = $derived(theme.modes.map((each) => ({ value: each, label: each === "light" ? "Light" : "Dark" })));
</script>

{#snippet tokenRow(token: ThemeToken)}
  {const value = $derived(values[token.name] ?? "")}
  {const id = $derived(`token-${mode}-${token.name.slice(2)}`)}
  {const colour = $derived(token.kind === "colour" ? parseColour(value) : null)}
  {const unreadable = $derived(token.kind === "colour" && value.trim() !== "" && colour === null)}
  <Row title={token.label}>
    {#snippet meta()}
      <code class="text-fg-subtle text-xs">{token.name}</code>
      <!-- The picker cannot show transparency, so say how see-through the colour is. -->
      {#if colour && colour.a < 1}<span class="text-fg-subtle text-xs">{Math.round(colour.a * 100)}% opaque</span>{/if}
    {/snippet}
    {#snippet control()}
      {#if token.kind === "colour"}
        <input
          type="color"
          class="border-line-strong rounded-control h-8 w-10 shrink-0 cursor-pointer border-[length:var(--border-w)] bg-transparent p-0.5"
          aria-label={`Pick ${token.label.toLowerCase()}`}
          value={pickerValue(value)}
          oninput={(event) => set(token.name, withAlphaOf((event.currentTarget as HTMLInputElement).value, colour))}
        />
      {/if}
      <!-- Named with aria-label: a visually hidden label is positioned absolutely, and here it would make the whole window scroll. -->
      <Input
        {id}
        aria-label={`${token.label}, ${mode} mode`}
        class={cn("w-64 font-mono text-xs", unreadable && "border-danger")}
        spellcheck={false}
        autocomplete="off"
        aria-invalid={unreadable || undefined}
        aria-describedby={unreadable ? `${id}-hint` : undefined}
        {value}
        oninput={(event) => set(token.name, (event.currentTarget as HTMLInputElement).value)}
      />
    {/snippet}
    {#snippet below()}
      {#if unreadable}
        <p id={`${id}-hint`} class="text-danger-fg text-xs">This is not a colour the editor can read. Write it as #rrggbb, or pick one.</p>
      {/if}
    {/snippet}
  </Row>
{/snippet}

<Page title={theme.name} description="One of your themes. Changes show in the preview straight away; save them to see them across the app." wide>
  {#snippet actions()}
    <Button variant="ghost" onclick={close}><ArrowLeft /> Back to Appearance</Button>
    {#if !inUse}
      <Button variant="outline" onclick={() => appearance.update({ theme: themeId })}>Use this theme</Button>
    {/if}
    <Button onclick={save} disabled={!dirty || saving}>Save theme</Button>
  {/snippet}
  {#snippet toolbar()}
    {#if modeOptions.length > 1}
      <Segmented label="Mode to edit" value={mode} options={modeOptions} onchange={(next) => (mode = next)} />
      <span class="text-fg-muted text-xs">Light and dark have their own colours. Shape, type and motion too, so set them in both.</span>
    {/if}
    {#if dirty}<span class="text-fg-muted ml-auto">Unsaved changes</span>{/if}
  {/snippet}

  <div class="flex items-start gap-8">
    <div class="flex min-w-0 flex-1 flex-col gap-8">
      <div class="flex max-w-xl flex-col gap-1.5">
        <Label for="theme-description">Description</Label>
        <Input id="theme-description" bind:value={description} maxlength={200} placeholder="A few words shown under the name" />
      </div>

      {#each colourGroups as group (group.title)}
        <Section title={group.title}>
          {#each group.tokens as token (token.name)}{@render tokenRow(token)}{/each}
        </Section>
      {/each}

      {#if otherGroups.length > 0}
        <Collapsible bind:open={moreOpen}>
          <CollapsibleTrigger class="text-brand-fg flex items-center gap-1.5 font-medium hover:underline">
            <ChevronDown class={cn("size-4 transition-transform", moreOpen && "rotate-180")} aria-hidden="true" />
            Shape, shadows, type and motion
          </CollapsibleTrigger>
          <CollapsibleContent class="mt-4 flex flex-col gap-8">
            {#each otherGroups as group (group.title)}
              <Section title={group.title}>
                {#each group.tokens as token (token.name)}{@render tokenRow(token)}{/each}
              </Section>
            {/each}
          </CollapsibleContent>
        </Collapsible>
      {/if}
    </div>

    <aside aria-labelledby="theme-preview-title" class="sticky top-0 flex w-[24rem] shrink-0 flex-col gap-3">
      <h2 id="theme-preview-title" class="text-fg text-lg">Preview, {mode} mode</h2>
      <!-- Above the preview, so it stays in view in this column that does not scroll. -->
      {#if warnings.length > 0}
        <Notice tone="warning" title={warnings.length === 1 ? "One pair may be hard to read" : `${warnings.length} pairs may be hard to read`}>
          <p>Text needs a contrast of at least {MINIMUM_CONTRAST} to 1 against what is behind it.</p>
          <ul class="mt-1.5 flex flex-col gap-0.5">
            {#each warnings.slice(0, 3) as warning (warning.label)}
              <li><span class="text-fg">{warning.label}</span>: {warning.ratio} to 1</li>
            {/each}
          </ul>
          {#if warnings.length > 3}<p class="mt-0.5">And {warnings.length - 3} more.</p>{/if}
        </Notice>
      {/if}
      <ThemePreview tokens={values} {mode} />
      {#if warnings.length === 0}
        <p class="text-fg-muted text-xs">Every pair of text and background checked here has a contrast of at least {MINIMUM_CONTRAST} to 1.</p>
      {/if}
    </aside>
  </div>
</Page>

<AlertDialog open={leaving} onOpenChange={(open) => (leaving = open)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Leave without saving?</AlertDialogTitle>
      <AlertDialogDescription>The changes you made to "{theme.name}" have not been saved and will be lost.</AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep editing</AlertDialogCancel>
      <AlertDialogAction onclick={onclose}>Leave</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
