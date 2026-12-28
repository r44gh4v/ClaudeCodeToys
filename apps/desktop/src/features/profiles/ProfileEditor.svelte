<!--
  Editing a profile. The form and the JSON view show one draft, so nothing is
  lost by going from one to the other.
-->
<script lang="ts">
  import { onDestroy } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { Button, Input, Label, Notice, Segmented, Textarea } from "@/design-system";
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

<div class="flex flex-col gap-4">
  <h2 class="text-fg text-lg">{draft.id ? "Edit profile" : "New profile"}</h2>
  {#each draft.notes as note (note)}
    <Notice tone="info">{note}</Notice>
  {/each}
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

  <!-- Outside the form: the list editors have forms of their own, and Enter in a setting must not save the profile. -->
  <div class="flex flex-col gap-2">
    <div class="flex items-center gap-3">
      <h3 class="text-fg flex-1 text-base">What it sets</h3>
      <Segmented
        label="How to edit the settings"
        value={view}
        options={[
          { value: "form", label: "Form" },
          { value: "json", label: "JSON" },
        ]}
        onchange={show}
      />
    </div>
    <p class="text-fg-muted text-xs">Only what is here is set when the profile is applied. Profiles are meant to be shared, so credentials are not allowed in them.</p>
    {#if stayedForInput && unfinished.length > 0}
      <Notice tone="warning">Press Add or Save value, or clear the box, before switching to JSON: {unfinished.join(", ")}.</Notice>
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
        class="font-mono text-xs leading-5"
        aria-invalid={parsed.error ? true : undefined}
      />
      {#if parsed.error}<p class="text-danger-fg text-xs" role="alert">{parsed.error}</p>{/if}
      <p class="text-fg-muted text-xs">
        Written like a settings file, with only the keys this profile should set.{parsed.error ? " The form can show it again once this is fixed." : ""} Applying adds to
        lists in the file and removes nothing.
      </p>
      {#if parsed.error === null}
        {#each findings as finding (`${finding.path.join(".")} ${finding.code} ${finding.message}`)}
          {#if finding.blocks}
            <p class="text-danger-fg text-xs" role="alert">{finding.message}</p>
          {:else}
            <Notice tone={finding.severity}>{finding.message}</Notice>
          {/if}
        {/each}
      {/if}
    {/if}
    {#if view === "json" && empty.length > 0}
      <p class="text-danger-fg text-xs" role="alert">No value yet for {empty.join(", ")}. Type one, or take the setting out.</p>
    {/if}
    {#if checked.error}<Notice tone="warning">The settings could not be checked: {checked.error.message}</Notice>{/if}
  </div>

  <div class="flex flex-wrap items-center justify-end gap-2">
    <p class="text-fg-muted mr-auto text-xs" role="status">
      {#if unfinished.length > 0}
        Not in the profile yet: {unfinished.join(", ")}.
      {:else if blocking.length > 0 || empty.length > 0}
        Fix what is marked above to save.
      {/if}
    </p>
    <Button type="button" variant="ghost" onclick={() => void cancel()}>Cancel</Button>
    <Button type="submit" form="profile-form" disabled={!canSave}>Save profile</Button>
  </div>
</div>
