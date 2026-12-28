<script lang="ts">
  import Copy from "@lucide/svelte/icons/copy";
  import Download from "@lucide/svelte/icons/download";
  import Layers from "@lucide/svelte/icons/layers";
  import Plus from "@lucide/svelte/icons/plus";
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
    CopyButton,
    EmptyState,
    ErrorState,
    Input,
    Label,
    LoadingRows,
    Notice,
    Page,
    Segmented,
    Textarea,
    scopeMeta,
  } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { BackendError, type ConfigScope, type JsonValue, type Profile, backend } from "@/lib/ipc";
  import OwnerChip from "@/components/OwnerChip.svelte";
  import CompareProfile from "./CompareProfile.svelte";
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

  const selectedId = $derived(router.location.query.id ?? profiles.data?.[0]?.id ?? null);
  const selected = $derived(profiles.data?.find((profile) => profile.id === selectedId) ?? null);

  // The profile being edited or created: a copy that is saved explicitly.
  interface Draft {
    id: string | null;
    name: string;
    description: string;
    json: string;
    /** What the reader should know about a draft that came from a file. */
    notes: string[];
  }
  let draft = $state<Draft | null>(null);
  // Choosing another profile closes the editor. Only the address counts: the
  // list being read again must not.
  const askedId = $derived(router.location.query.id);
  $effect(() => {
    void askedId;
    draft = null;
  });
  /** The draft as it was opened. Empty for one that is worth keeping even untouched. */
  let opened = $state("");
  const written = (value: Draft) => JSON.stringify([value.name, value.description, value.json]);
  onMount(() =>
    drafts.guard({
      dirty: () => draft !== null && written(draft) !== opened,
      label: () => "the profile you were writing",
      discard: () => (draft = null),
    }),
  );

  /** Opens a draft, asking first when it would replace unsaved work. */
  async function open(next: Draft, unsaved = false) {
    if (!(await drafts.confirmLeave())) return;
    opened = unsaved ? "" : written(next);
    draft = next;
  }

  const pretty = (value: JsonValue) => JSON.stringify(value, null, 2);
  const draftError = $derived.by(() => {
    if (!draft) return null;
    try {
      const parsed: unknown = JSON.parse(draft.json);
      return typeof parsed === "object" && parsed !== null && !Array.isArray(parsed) ? null : "A profile must be a JSON object, written between { and }.";
    } catch (error) {
      return error instanceof Error ? error.message : "Not valid JSON";
    }
  });

  function report(error: unknown, fallback: string) {
    toast.error(error instanceof BackendError ? error.message : fallback);
  }

  function edit(profile: Profile, asCopy: boolean) {
    void open({ id: asCopy ? null : profile.id, name: asCopy ? `${profile.name} (copy)` : profile.name, description: profile.description, json: pretty(profile.settings), notes: [] });
  }

  let target = $state<ConfigScope>("user");
  const targets = $derived(
    (["user", "project", "local"] as const).map((scope) => ({
      value: scope,
      label: scopeMeta[scope].label,
      title: scope !== "user" && !project ? "Choose a project first" : scopeMeta[scope].affects,
      disabled: scope !== "user" && !project,
    })),
  );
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
    if (!draft || draftError || saving) return;
    saving = true;
    try {
      const saved = await backend.call("profiles_save", {
        id: draft.id,
        name: draft.name,
        description: draft.description,
        settings: JSON.parse(draft.json) as JsonValue,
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
  description="A profile is a named set of settings. Applying one changes only the settings it names and leaves everything else in the file as it is."
  wide
>
  {#snippet actions()}
    <Button variant="outline" onclick={capture} title={`Start a profile from your current ${scopeMeta[target].label.toLowerCase()} settings, with credentials left out`}>
      <Copy /> From current settings
    </Button>
    <Button variant="outline" onclick={() => fileInput?.click()} title="Open a profile file someone shared with you. It opens for checking; nothing is saved or applied yet"><Upload /> Import</Button>
    <input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Profile file to import" onchange={importFile} />
    <Button onclick={() => void open({ id: null, name: "", description: "", json: "{\n  \n}", notes: [] })}><Plus /> New profile</Button>
  {/snippet}

  {#if profiles.isPending}
    <LoadingRows rows={4} label="Loading profiles" />
  {:else if profiles.error}
    <ErrorState message={profiles.error.message} detail={profiles.error.detail} onretry={() => profiles.refetch()} />
  {:else}
    <div class="flex items-start gap-6">
      <nav aria-label="Profiles" class="w-[19rem] shrink-0">
        <ul class="bg-surface rounded-surface divide-line-subtle shadow-raised divide-y border-[length:var(--border-w)]">
          {#each profiles.data ?? [] as profile (profile.id)}
            <li>
              <a
                href={router.href("profiles", { id: profile.id })}
                aria-current={profile.id === selectedId && !draft ? "true" : undefined}
                class={cn("block px-3.5 py-2.5 transition-colors", profile.id === selectedId && !draft ? "bg-selected" : "hover:bg-hover")}
              >
                <span class="text-fg flex items-center gap-2 font-medium">
                  <span class="min-w-0 flex-1 truncate">{profile.name}</span>
                  <OwnerChip owner={profile.owner} />
                </span>
                <span class="text-fg-muted mt-0.5 line-clamp-2 block text-xs">{profile.description}</span>
              </a>
            </li>
          {/each}
        </ul>
      </nav>

      <div class="min-w-0 flex-1">
        {#if draft}
          <form
            class="flex flex-col gap-4"
            onsubmit={(event) => {
              event.preventDefault();
              void save();
            }}
          >
            <h2 class="text-fg text-lg">{draft.id ? "Edit profile" : "New profile"}</h2>
            {#each draft.notes as note (note)}
              <Notice tone="info">{note}</Notice>
            {/each}
            <div class="flex flex-col gap-1.5">
              <Label for="profile-name">Name</Label>
              <Input id="profile-name" bind:value={draft.name} placeholder="Team defaults" />
            </div>
            <div class="flex flex-col gap-1.5">
              <Label for="profile-description">Description</Label>
              <Input id="profile-description" bind:value={draft.description} placeholder="What this profile is for" />
            </div>
            <div class="flex flex-col gap-1.5">
              <Label for="profile-json">Settings</Label>
              <Textarea id="profile-json" bind:value={draft.json} rows={14} spellcheck={false} class="font-mono text-xs leading-5" aria-invalid={draftError ? true : undefined} />
              {#if draftError}<p class="text-danger-fg text-xs" role="alert">{draftError}</p>{/if}
              <p class="text-fg-muted text-xs">
                Written like a settings file, with only the keys this profile should set. Profiles are meant to be shared, so credentials are not allowed in them.
              </p>
            </div>
            <div class="flex justify-end gap-2">
              <Button type="button" variant="ghost" onclick={() => (draft = null)}>Cancel</Button>
              <Button type="submit" disabled={!draft.name.trim() || draftError !== null || saving}>Save profile</Button>
            </div>
          </form>
        {:else if selected}
          <div class="flex flex-col gap-5">
            <div class="flex items-start gap-3">
              <div class="min-w-0 flex-1">
                <h2 class="text-fg text-lg">{selected.name}</h2>
                <p class="text-fg-muted mt-0.5 max-w-[62ch]">{selected.description}</p>
              </div>
              <Button variant="ghost" size="sm" onclick={() => exportProfile(selected)} title="Save this profile as a file to share"><Download /> Export</Button>
              <Button variant="ghost" size="sm" onclick={() => edit(selected, true)}><Copy /> Duplicate</Button>
              {#if selected.owner === "user"}
                <Button variant="ghost" size="sm" onclick={() => edit(selected, false)}>Edit</Button>
                <Button variant="ghost" size="icon-sm" aria-label={`Delete the profile ${selected.name}`} onclick={() => (deleting = selected)}><Trash2 /></Button>
              {/if}
            </div>

            <section class="bg-surface rounded-surface shadow-raised flex flex-col gap-3 border-[length:var(--border-w)] p-4">
              <h3 class="text-fg text-base">Apply it</h3>
              <div class="flex flex-wrap items-center gap-3">
                <span class="text-fg-muted">to</span>
                <Segmented label="Which settings file" value={target} options={targets} onchange={(scope) => (target = scope)} />
                <span class="text-fg-muted">settings</span>
                <div class="flex-1"></div>
                <Button disabled={changes.busy} onclick={() => apply(selected)}>Review and apply</Button>
              </div>
              <p class="text-fg-muted text-xs">
                {scopeMeta[target].affects}. You see the exact change first, and it can be undone from History. List entries are added to what is already there.
              </p>
            </section>

            {#key selected.id}
              <CompareProfile profile={selected} profiles={profiles.data ?? []} scope={target} projectRoot={project?.path ?? null} />
            {/key}

            <div>
              <div class="mb-1.5 flex items-center gap-2">
                <h3 class="text-fg flex-1 text-base">What it sets</h3>
                <CopyButton text={pretty(selected.settings)} label="Copy" />
              </div>
              <pre class="bg-sunken text-fg rounded-control overflow-x-auto p-3 font-mono text-xs leading-5">{pretty(selected.settings)}</pre>
            </div>
            {#if selected.owner === "builtIn"}
              <Notice tone="info">Built-in profiles cannot be changed. Duplicate one to make your own version.</Notice>
            {/if}
          </div>
        {:else}
          <div class="bg-surface rounded-surface border-[length:var(--border-w)]">
            <EmptyState icon={Layers} title="Choose a profile" description="Its settings and the option to apply it open here." />
          </div>
        {/if}
      </div>
    </div>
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
