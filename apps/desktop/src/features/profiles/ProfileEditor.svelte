<!--
  Editing a profile. The form and the JSON view show one draft, so nothing is
  lost by going from one to the other.
-->
<script lang="ts">
  import { onDestroy } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { Button, Card, Chip, CodeText, Input, Label, Notice, Section, Segmented, Textarea } from "@/design-system";
  import { useCommand } from "@/lib/query";
  import { type Guard, drafts } from "@/stores/drafts.svelte";
  import ProfileSettings from "./ProfileSettings.svelte";
  import { type Draft, type Settings, parseSettings, stillEmpty } from "./model";

  interface Props {
    draft: Draft;
    /** The page's own guard for this draft: what else is unsaved is in a box of the form. */
    guard: Guard;
    saving: boolean;
    onsave: () => void;
    oncancel: () => void;
  }

  let { draft = $bindable(), guard, saving, onsave, oncancel }: Props = $props();

  // The editor is made anew for each draft, so these start with it.
  const prefix = `profile-draft:${draft.serial}:`;
  onDestroy(() => drafts.deleteUnder(prefix));
  const unfilled = new SvelteSet<string>();
  let view = $state<"form" | "json">("form");

  const parsed = $derived(parseSettings(draft.json));
  const checked = useCommand("profiles_check", () => ({ settings: parsed.settings ?? {} }), { enabled: () => parsed.settings !== null, keepPrevious: true });
  const findings = $derived(checked.data ?? []);
  const blocking = $derived(findings.filter((finding) => finding.blocks));

  // Something typed in a box of the form and not put into the profile yet.
  const unfinished = $derived(drafts.unsavedBesides(guard));
  let stayedForInput = $state(false);

  // The JSON view cannot mask, so a draft holding a credential is shown there only when asked for.
  let hidden = $state(false);

  const empty = $derived(stillEmpty(parsed.settings, unfilled));
  const canSave = $derived(draft.name.trim() !== "" && parsed.error === null && blocking.length === 0 && unfinished.length === 0 && empty.length === 0 && !saving);

  function show(next: "form" | "json") {
    if (next === view) return;
    if (next === "json") {
      stayedForInput = unfinished.length > 0;
      if (stayedForInput) return;
      hidden = findings.some((finding) => finding.code === "profile.credential");
    } else if (parsed.error !== null) return;
    view = next;
  }

  function change(settings: Settings) {
    draft.json = JSON.stringify(settings, null, 2);
  }

  // Asks first when there is work to lose, as the other forms do.
  async function cancel() {
    const dirty = () => guard.dirty() || unfinished.length > 0;
    if (await drafts.confirmClose({ ...guard, dirty })) oncancel();
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (canSave) onsave();
  }
</script>

{#snippet line(text: string, tone: "info" | "warning" | "danger", role: "alert" | "status")}
  <p class="px-row-x" {role}>
    <Chip {tone} class="items-baseline whitespace-normal"><span class="min-w-0 wrap-anywhere"><CodeText {text} /></span></Chip>
  </p>
{/snippet}

<div class="gap-section flex min-w-0 flex-col">
  <div class="flex flex-col gap-2">
    <h2 class="text-fg px-row-x text-lg">{draft.id ? "Edit profile" : "New profile"}</h2>
    {#each draft.notes as note (note)}
      {@render line(note, "info", "status")}
    {/each}
    <Card>
      <form id="profile-form" class="flex flex-col gap-4" onsubmit={submit}>
        <div class="flex flex-col gap-1.5">
          <Label for="profile-name">Name</Label>
          <Input id="profile-name" bind:value={draft.name} placeholder="Team defaults" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="profile-description">Description</Label>
          <Input id="profile-description" bind:value={draft.description} placeholder="What this profile is for" />
        </div>
      </form>
    </Card>
  </div>

  <!-- Outside the form: the list editors have forms of their own, and Enter in a setting must not save the profile. -->
  <Section title="What it sets" description="Only what is here is set when the profile is applied. Profiles are meant to be shared, so credentials are not allowed in them." plain>
    {#snippet aside()}
      <Segmented
        label="How to edit the settings"
        value={view}
        options={[
          { value: "form", label: "Form" },
          { value: "json", label: "JSON" },
        ]}
        onchange={show}
      />
    {/snippet}
    {#if stayedForInput && unfinished.length > 0}
      {@render line(`Press Add or Save value, or clear the box, before switching to JSON: ${unfinished.join(", ")}.`, "warning", "alert")}
    {/if}

    {#if view === "form" && parsed.settings !== null}
      <ProfileSettings settings={parsed.settings} {findings} onchange={change} draftPrefix={prefix} {unfilled} />
    {:else if hidden}
      <Notice tone="warning" title="This draft holds a credential">
        The JSON view shows it as it is written. Check that no one else can see your screen first, or use the form, which keeps it hidden.
        {#snippet actions()}
          <Button variant="outline" size="sm" onclick={() => (hidden = false)}>Show the JSON, including the credential</Button>
        {/snippet}
      </Notice>
    {:else}
      <Textarea
        aria-label="Settings"
        bind:value={draft.json}
        rows={14}
        spellcheck={false}
        class="bg-surface! rounded-surface px-row-x py-row-y font-mono text-xs leading-5"
        aria-invalid={parsed.error ? true : undefined}
      />
      {#if parsed.error}{@render line(parsed.error, "danger", "alert")}{/if}
      <p class="text-fg-muted px-row-x text-xs">
        Written like a settings file, with only the keys this profile should set.{parsed.error ? " The form can show it again once this is fixed." : ""} Applying adds to
        lists in the file and removes nothing.
      </p>
      {#if parsed.error === null}
        {#each findings as finding (`${finding.path.join(".")} ${finding.code} ${finding.message}`)}
          {@render line(finding.message, finding.blocks ? "danger" : finding.severity, finding.blocks || finding.severity !== "info" ? "alert" : "status")}
        {/each}
      {/if}
    {/if}
    {#if view === "json" && empty.length > 0}
      {@render line(`No value yet for ${empty.join(", ")}. Type one, or take the setting out.`, "danger", "alert")}
    {/if}
    {#if checked.error}{@render line(`The settings could not be checked: ${checked.error.message}`, "warning", "alert")}{/if}
  </Section>

  <div class="bg-app border-line-subtle sticky -bottom-6 z-10 -mx-2 -mb-6 flex flex-wrap items-center justify-end gap-2 border-t ps-2 pe-[calc(var(--row-x)+var(--spacing)*2)] pt-3 pb-6" data-save-bar>
    <p class="text-fg-muted ps-row-x mr-auto text-xs" role="status">
      {#if unfinished.length > 0}
        Not in the profile yet: {unfinished.join(", ")}.
      {:else if parsed.error !== null || blocking.length > 0 || empty.length > 0}
        Fix what is marked above to save.
      {:else if draft.name.trim() === ""}
        Give it a name first.
      {/if}
    </p>
    <Button type="button" variant="ghost" onclick={() => void cancel()}>Cancel</Button>
    <Button type="submit" form="profile-form" disabled={!canSave}>Save profile</Button>
  </div>
</div>
