<script lang="ts">
  import Copy from "@lucide/svelte/icons/copy";
  import Download from "@lucide/svelte/icons/download";
  import Lock from "@lucide/svelte/icons/lock";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import Upload from "@lucide/svelte/icons/upload";
  import { onMount } from "svelte";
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
    Card,
    CopyButton,
    ErrorState,
    ListDetail,
    LoadingRows,
    Page,
    RowMenu,
    type RowMenuItem,
    Section,
    Segmented,
    isSideBySide,
    scopeMeta,
  } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { BackendError, type ConfigScope, type JsonValue, type Profile, backend } from "@/lib/ipc";
  import LevelSentence from "@/components/LevelSentence.svelte";
  import OwnerChip from "@/components/OwnerChip.svelte";
  import CompareProfile from "./CompareProfile.svelte";
  import ProfileEditor from "./ProfileEditor.svelte";
  import ProfileSettings from "./ProfileSettings.svelte";
  import { type Draft, type Settings, parseSettings } from "./model";
  import { saveTextFile } from "@/lib/native";
  import { refresh, useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const profiles = useCommand("profiles_list", () => null);

  // Beside the list the first one is open already. One above the other, the list comes first,
  // but a profile that is on screen when the window narrows stays there.
  const side = $derived(isSideBySide());
  let shownFirst = $state<string | null>(null);
  $effect(() => {
    if (side && !router.location.query.id) shownFirst = profiles.data?.[0]?.id ?? null;
  });
  const selectedId = $derived(router.location.query.id ?? (side ? (profiles.data?.[0]?.id ?? null) : shownFirst));
  const selected = $derived(profiles.data?.find((profile) => profile.id === selectedId) ?? null);

  // The profile being edited or created: a copy that is saved explicitly.
  let draft = $state<Draft | null>(null);
  let opens = 0;
  // Choosing another profile closes the editor. Only the address counts: the
  // list being read again must not.
  const askedId = $derived(router.location.query.id);
  $effect(() => {
    void askedId;
    draft = null;
  });
  /** The draft as it was opened. Empty for one that is worth keeping even untouched. */
  let opened = $state("");
  // Settings are compared by what they hold, so that laying the text out again is not a change.
  const written = (value: Draft) => JSON.stringify([value.name, value.description, parseSettings(value.json).settings ?? value.json]);
  const guard = {
    dirty: () => draft !== null && written(draft) !== opened,
    label: () => "the profile you were writing",
    discard: () => (draft = null),
  };
  onMount(() => drafts.guard(guard));

  /** Opens a draft, asking first when it would replace unsaved work. */
  async function open(next: Omit<Draft, "serial">, unsaved = false) {
    if (!(await drafts.confirmLeave())) return;
    const fresh = { ...next, serial: ++opens };
    opened = unsaved ? "" : written(fresh);
    draft = fresh;
  }

  const pretty = (value: JsonValue) => JSON.stringify(value, null, 2);
  // How the selected profile's settings are looked at.
  let view = $state<"form" | "json">("form");

  function report(error: unknown, fallback: string) {
    toast.error(error instanceof BackendError ? error.message : fallback);
  }

  function edit(profile: Profile, asCopy: boolean) {
    void open({ id: asCopy ? null : profile.id, name: asCopy ? `${profile.name} (copy)` : profile.name, description: profile.description, json: pretty(profile.settings), notes: [] });
  }

  let target = $state<ConfigScope>("user");
  $effect(() => {
    if (!project && target !== "user") target = "user";
  });

  async function capture() {
    try {
      const captured = await backend.call("profiles_capture", { id: "", environment: session.environment, projectRoot: project?.path ?? null, scope: target });
      await open({ id: null, name: "", description: captured.description, json: pretty(captured.settings), notes: [] }, true);
    } catch (error) {
      report(error, "The settings could not be read.");
    }
  }

  // Pressing Save twice must not make two profiles.
  let saving = $state(false);
  async function save() {
    const settings = draft ? parseSettings(draft.json).settings : null;
    if (!draft || !settings || saving) return;
    saving = true;
    try {
      const saved = await backend.call("profiles_save", {
        id: draft.id,
        name: draft.name,
        description: draft.description,
        settings,
      });
      await refresh("profiles_list");
      draft = null;
      router.replaceQuery({ id: saved.id });
      toast.success(`Saved the profile "${saved.name}"`);
    } catch (error) {
      report(error, "The profile could not be saved.");
    } finally {
      saving = false;
    }
  }

  // Deleting asks first: the notice with "Undo" is gone after a few seconds.
  let deleting = $state<Profile | null>(null);
  async function remove(profile: Profile) {
    deleting = null;
    try {
      await backend.call("profiles_delete", { id: profile.id });
      await refresh("profiles_list");
      router.replaceQuery({ id: undefined });
      toast.success(`Deleted the profile "${profile.name}"`, { action: { label: "Undo", onClick: () => void bringBack(profile) } });
    } catch (error) {
      report(error, "The profile could not be deleted.");
    }
  }

  async function bringBack(profile: Profile) {
    try {
      const saved = await backend.call("profiles_restore", { id: profile.id });
      await refresh("profiles_list");
      router.replaceQuery({ id: saved.id });
    } catch (error) {
      report(error, "The profile could not be brought back.");
    }
  }

  async function exportProfile(profile: Profile) {
    try {
      const file = await backend.call("profiles_export", { id: profile.id });
      const outcome = await saveTextFile(file.name, file.text);
      if (outcome.kind === "cancelled") return;
      const leftOut = file.leftOut > 0 ? "What looked like a credential was left out. " : "";
      toast.success(outcome.kind === "saved" ? `Saved the profile to ${outcome.path}` : `Downloaded ${file.name}`, {
        description: `${leftOut}Anyone can bring it into their own ClaudeCodeToys with Import.`,
      });
    } catch (error) {
      report(error, "The profile could not be exported.");
    }
  }

  // Import: the chosen file is read here and checked by the backend. It opens as a draft; nothing is saved yet.
  let fileInput = $state<HTMLInputElement | null>(null);
  async function importFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    // Cleared so that choosing the same file again is noticed.
    input.value = "";
    if (!file) return;
    if (file.size > 256 * 1024) {
      toast.error("That file is too large to be a profile.");
      return;
    }
    try {
      const imported = await backend.call("profiles_import", { text: await file.text() });
      await open({ id: null, name: imported.profile.name, description: imported.profile.description, json: pretty(imported.profile.settings), notes: imported.notes }, true);
    } catch (error) {
      report(error, "That file could not be read as a profile.");
    }
  }

  /** The way back to the list, where the list and the profile do not fit side by side. */
  async function close() {
    if (!(await drafts.confirmLeave())) return;
    draft = null;
    shownFirst = null;
    router.replaceQuery({ id: undefined });
  }

  /** What is done seldom with a profile. */
  function actionsOf(profile: Profile): RowMenuItem[] {
    const items: RowMenuItem[] = [
      { label: "Duplicate", icon: Copy, onselect: () => edit(profile, true) },
      { label: "Export to a file", icon: Download, hint: "To share it", onselect: () => void exportProfile(profile) },
    ];
    if (profile.owner === "user") items.push({ label: "Delete", icon: Trash2, danger: true, onselect: () => (deleting = profile) });
    return items;
  }

  async function apply(profile: Profile) {
    try {
      const request = await backend.call("profiles_plan", { id: profile.id, environment: session.environment, projectRoot: project?.path ?? null, scope: target });
      await changes.apply(request, {
        feature: "profiles",
        summary: `Applied the profile "${profile.name}" to ${scopeMeta[target].label.toLowerCase()} settings`,
        review: true,
        confirmLabel: "Apply profile",
      });
    } catch (error) {
      report(error, "The profile could not be applied.");
    }
  }
</script>

<Page
  title="Profiles"
  description="A profile is a named set of settings; applying one changes only the settings it names."
  split
>
  {#snippet actions()}
    <Button onclick={() => void open({ id: null, name: "", description: "", json: "{}", notes: [] })}>New profile</Button>
    <Button variant="outline" onclick={capture} title={`Start a profile from your current ${scopeMeta[target].label.toLowerCase()} settings, with credentials left out`}>
      From current settings
    </Button>
    <RowMenu
      label="More for profiles"
      boxed
      items={[{ label: "Import from a file", icon: Upload, hint: "Nothing is saved or applied yet", onselect: () => fileInput?.click() }]}
    />
  {/snippet}
  {#snippet level()}
    <LevelSentence value={target} scopes={["user", "project", "local"]} onchange={(next) => (target = next as ConfigScope)} />
  {/snippet}

  <input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Profile file to import" onchange={importFile} />

  {#if profiles.isPending}
    <LoadingRows rows={4} label="Loading profiles" />
  {:else if profiles.error}
    <ErrorState message={profiles.error.message} detail={profiles.error.detail} onretry={() => profiles.refetch()} />
  {:else}
    <ListDetail chosen={draft !== null || selected !== null} backLabel="All profiles" onback={close}>
      {#snippet list()}
        <nav aria-label="Profiles" class="min-w-0">
          {#if profiles.data?.length === 0}<p class="text-fg-muted px-row-x text-xs">No profiles yet.</p>{/if}
          <ul class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)] empty:hidden" data-rows>
            {#each profiles.data ?? [] as profile (profile.id)}
              <li class="flex flex-col overflow-hidden">
                <a
                  href={router.href("profiles", { id: profile.id })}
                  aria-current={profile.id === selectedId && !draft ? "true" : undefined}
                  class={cn(
                    "px-row-x py-row-y text-fg block rounded-[inherit] no-underline -outline-offset-2 transition-colors",
                    profile.id === selectedId && !draft ? "bg-selected" : "hover:bg-hover",
                  )}
                >
                  <span class="flex items-baseline gap-3 font-medium">
                    <span class="min-w-0 flex-1 truncate">{profile.name}</span>
                    <OwnerChip owner={profile.owner} />
                  </span>
                  <span class="text-fg-muted mt-0.75 line-clamp-2 text-xs">{profile.description}</span>
                </a>
              </li>
            {/each}
          </ul>
        </nav>
      {/snippet}

      {#snippet detail()}
        {#if draft}
          {#key draft.serial}
            <ProfileEditor bind:draft {guard} {saving} onsave={() => void save()} oncancel={() => (draft = null)} />
          {/key}
        {:else if selected}
          <div class="gap-section flex min-w-0 flex-col">
            <div class="flex flex-col gap-2">
              <div class="ps-row-x flex flex-wrap items-start gap-3">
                <div class="min-w-0 flex-1 basis-48">
                  <h2 class="text-fg text-lg wrap-anywhere">{selected.name}</h2>
                  <p class="text-fg-muted mt-0.5 max-w-[62ch]">{selected.description}</p>
                </div>
                <div class="flex items-center gap-2">
                  <Button disabled={changes.busy} onclick={() => apply(selected)}>Review and apply</Button>
                  {#if selected.owner === "user"}
                    <Button variant="outline" onclick={() => edit(selected, false)}>Edit</Button>
                  {/if}
                  <RowMenu label={`More for ${selected.name}`} items={actionsOf(selected)} boxed />
                </div>
              </div>
              <p class="text-fg-muted px-row-x text-xs">
                You see the exact change first, and it can be undone from History. List entries are added to what is already there.
              </p>
              {#if selected.owner === "builtIn"}
                <p class="text-fg-muted px-row-x flex items-start gap-2 text-xs">
                  <Lock class="size-icon-sm mt-0.5 shrink-0" />
                  Built-in profiles cannot be changed. Duplicate one to make your own version.
                </p>
              {/if}
            </div>

            {#key selected.id}
              <CompareProfile profile={selected} profiles={profiles.data ?? []} scope={target} projectRoot={project?.path ?? null} />
            {/key}

            <Section title="What it sets" plain>
              {#snippet aside()}
                {#if view === "json"}<CopyButton text={pretty(selected.settings)} label="Copy" />{/if}
                <Segmented
                  label="How to show the settings"
                  value={view}
                  options={[
                    { value: "form", label: "Form" },
                    { value: "json", label: "JSON" },
                  ]}
                  onchange={(next) => (view = next)}
                />
              {/snippet}
              {#if view === "form"}
                {#key selected.id}
                  <ProfileSettings settings={selected.settings as Settings} draftPrefix={`profile-view:${selected.id}:`} />
                {/key}
              {:else}
                <Card><pre class="text-fg overflow-x-auto font-mono text-xs leading-5">{pretty(selected.settings)}</pre></Card>
              {/if}
            </Section>
          </div>
        {:else if profiles.data?.length === 0}
          <Card class="text-fg-muted py-12 text-center">A profile keeps settings you use together. Make one with New profile, or start from your current settings.</Card>
        {:else}
          <Card class="text-fg-muted py-12 text-center">Choose one from the list. Its settings and the option to apply it open here.</Card>
        {/if}
      {/snippet}
    </ListDetail>
  {/if}
</Page>

<AlertDialog open={deleting !== null} onOpenChange={(open) => !open && (deleting = null)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Delete the profile "{deleting?.name}"?</AlertDialogTitle>
      <AlertDialogDescription>
        It is removed from ClaudeCodeToys. Settings it has already been applied to stay as they are. Export it first if you may want it again.
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <Button variant="outline" class="sm:mr-auto" onclick={() => deleting && void exportProfile(deleting)}><Download /> Export first</Button>
      <AlertDialogCancel>Keep it</AlertDialogCancel>
      <AlertDialogAction onclick={() => deleting && void remove(deleting)}>Delete</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
