<!--
  A list of documents on the left and an editor on the right. The
  Instructions, Skills and Agents pages are this view with different kinds.
-->
<script lang="ts" module>
  import type { DocKind } from "@/lib/ipc";

  export interface KindLabel {
    /** "skill" */
    noun: string;
    /** "Skills" */
    plural: string;
    /** One line shown under the group title. */
    hint: string;
  }

  export type KindLabels = Partial<Record<DocKind, KindLabel>>;
</script>

<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Plus from "@lucide/svelte/icons/plus";
  import Search from "@lucide/svelte/icons/search";
  import Upload from "@lucide/svelte/icons/upload";
  import { toast } from "svelte-sonner";
  import MiddleEllipsis from "@/components/MiddleEllipsis.svelte";
  import SplitLoading from "@/components/SplitLoading.svelte";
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
    Chip,
    CodeText,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    ErrorState,
    Input,
    isSideBySide,
    Label,
    ListDetail,
    Page,
    RadioGroup,
    RadioGroupItem,
    RowMenu,
    type RowMenuItem,
    Section,
    scopeMeta,
  } from "@/design-system";
  import { ownerMeta } from "@/components/OwnerChip.svelte";
  import { cn } from "@/lib/cn";
  import { returnFocus } from "@/lib/focus-return";
  import { withArticle } from "@/lib/format";
  import { showHidden } from "@/lib/hidden";
  import { BackendError, type ConfigScope, type CopyDocArgs, type DocItem, type FileRef, backend } from "@/lib/ipc";
  import { refreshAll, useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import DocumentEditor from "./DocumentEditor.svelte";
  import { memoryNote, placeChoice, placeWord, replacedBy, suggestName } from "./model";
  import NameWarnings from "./NameWarnings.svelte";
  import SaveTemplateDialog from "./SaveTemplateDialog.svelte";
  import TemplatePicker, { STARTER_KEY, templateKey } from "./TemplatePicker.svelte";

  interface Props {
    title: string;
    description: string;
    kinds: readonly DocKind[];
    labels: KindLabels;
  }

  let { title, description, kinds, labels }: Props = $props();

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const docs = useCommand(
    "docs_list",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null, kinds: [...kinds] }),
    { enabled: () => !projects.isPending },
  );

  const items = $derived(docs.data?.items ?? []);

  // The list is narrowed by the backend, which also looks inside each file.
  let search = $state("");
  let wanted = $state("");
  $effect(() => {
    const next = search.trim();
    const timer = setTimeout(() => (wanted = next), 250);
    return () => clearTimeout(timer);
  });
  const found = useCommand(
    "docs_search",
    () => ({ query: { environment: session.environment, projectRoot: project?.path ?? null, kinds: [...kinds] }, text: wanted }),
    { enabled: () => !projects.isPending && wanted !== "", keepPrevious: true },
  );
  const shown = $derived(wanted && found.data && !found.error ? items.filter((item) => found.data.includes(item.file.path)) : items);
  const selectedPath = $derived(router.location.query.file ?? null);
  const listed = $derived(items.find((item) => item.file.path === selectedPath) ?? null);
  // A document deleted on disk while it was being edited stays open, so the text is not lost.
  let lastListed = $state.raw<DocItem | null>(null);
  $effect(() => {
    if (listed) lastListed = listed;
  });
  const selected = $derived(
    listed ??
      (lastListed && lastListed.file.path === selectedPath && drafts.get(`${lastListed.file.environment}:${lastListed.file.path}`) ? lastListed : null),
  );

  const side = $derived(isSideBySide());

  // A document being created: planned by the backend, not yet on disk.
  let creating = $state<{ kind: DocKind; file: FileRef; template: string; imported?: boolean } | null>(null);
  const showingNew = $derived(creating !== null && (selectedPath === null || selectedPath === creating.file.path) && selected === null);

  function fieldsFor(kind: DocKind) {
    return docs.data?.fieldSets.find((set) => set.kind === kind)?.fields ?? [];
  }

  // A new document belongs to the project it was planned for.
  const plannedFor = $derived(`${session.environment} ${session.projectId}`);
  $effect(() => {
    void plannedFor;
    creating = null;
  });

  // Where the list stands beside the editor, the first entry opens with the
  // page, and with the list of another project. It is chosen once: a search or
  // a file that appears later does not change what is open.
  let openedFor: string | null = null;
  $effect(() => {
    if (!side || !docs.data || openedFor === plannedFor) return;
    const another = openedFor !== null;
    openedFor = plannedFor;
    if (creating || (selectedPath !== null && (!another || listed))) return;
    const first = kinds.flatMap((kind) => items.filter((item) => item.kind === kind))[0];
    if (first) router.replaceQuery({ file: first.file.path }, { keepDrafts: true });
  });

  async function select(item: DocItem) {
    if (item.file.path === selectedPath && !creating) return;
    if (!(await drafts.confirmLeave())) return;
    creating = null;
    router.replaceQuery({ file: item.file.path });
  }

  /** The way back to the list, where the list and the editor do not fit side by side. */
  async function close() {
    if (!(await drafts.confirmLeave())) return;
    creating = null;
    router.replaceQuery({ file: undefined });
  }

  const importing = (kind: DocKind): RowMenuItem[] => [{ label: "Import from a file", icon: Upload, onselect: () => chooseFile(kind) }];
  /** A page of one kind has its buttons in the head; with several kinds, each group has its own. */
  const only = $derived(kinds.length === 1 ? kinds[0]! : null);
  /** A search that fits nothing is said once, not once in every group. */
  const nothingFound = $derived(wanted !== "" && found.data !== undefined && !found.error && !found.isPlaceholderData && items.length > 0 && shown.length === 0);
  /** Nothing of any kind here: one card says so, in place of the list and the editor. */
  const none = $derived(!docs.isPending && !docs.error && items.length === 0 && selected === null && !showingNew);
  // With no groups on screen, what their buttons offer is in the head's menu.
  const headActions = $derived<RowMenuItem[]>(
    only
      ? importing(only)
      : [
          ...kinds.slice(1).map((kind) => ({ label: `New ${labels[kind]?.noun}`, icon: Plus, onselect: () => openDialog(kind) })),
          ...kinds.map((kind, index) => ({ label: `Import ${withArticle(labels[kind]?.noun ?? "file")} from a file`, icon: Upload, group: index === 0, onselect: () => chooseFile(kind) })),
        ],
  );

  // New document dialog.
  let dialogOpen = $state(false);
  let chosenKind = $state<DocKind | null>(null);
  const newKind = $derived(chosenKind ?? kinds[0]!);
  let newScope = $state<ConfigScope>("user");
  let newName = $state("");
  let planning = $state(false);

  const SCOPE_ORDER: readonly ConfigScope[] = ["user", "project", "local", "managed"];
  /** The levels a document of this kind can be created at, given the chosen project. */
  function scopesOf(kind: DocKind): ConfigScope[] {
    const scopes = new Set((docs.data?.locations ?? []).filter((location) => location.kind === kind).map((location) => location.scope));
    return [...scopes].sort((a, b) => SCOPE_ORDER.indexOf(a) - SCOPE_ORDER.indexOf(b));
  }
  const scopesFor = $derived(scopesOf(newKind));
  $effect(() => {
    if (scopesFor.length > 0 && !scopesFor.includes(newScope)) newScope = scopesFor[0]!;
  });

  // Templates: the built-in one and the user's own, for every kind on this page.
  const templates = useCommand("templates_list", () => ({ kinds: [...kinds] }));
  const templatesFor = $derived((templates.data ?? []).filter((template) => template.kind === newKind));
  let templateChoice = $state(STARTER_KEY);
  let savingTemplate = $state<{ kind: DocKind; noun: string; text: string; name: string } | null>(null);

  // A file brought from elsewhere, waiting for a name and a place.
  let imported = $state<{ fileName: string; text: string } | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);
  let importKind: DocKind = "skill";

  function chooseFile(kind: DocKind) {
    importKind = kind;
    fileInput?.click();
  }

  async function importFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    if (file.size > 512 * 1024) {
      toast.error("That file is too large. The limit is 512 KB.");
      return;
    }
    const text = await file.text();
    openDialog(importKind);
    imported = { fileName: file.name, text };
    newName = suggestName(file.name, text);
  }

  function openDialog(kind: DocKind) {
    imported = null;
    chosenKind = kind;
    newName = "";
    templateChoice = STARTER_KEY;
    dialogOpen = true;
  }

  async function plan() {
    planning = true;
    try {
      const chosen = templatesFor.find((template) => templateKey(template) === templateChoice);
      const target = { environment: session.environment, projectRoot: project?.path ?? null, kind: newKind, scope: newScope, name: newName.trim() };
      const planned = imported
        ? await backend.call("docs_import", { ...target, text: imported.text })
        : await backend.call("docs_new_from_template", {
            ...target,
            template: chosen ? { kind: chosen.kind, owner: chosen.owner, name: chosen.name } : { kind: newKind, owner: "builtIn", name: "starter" },
          });
      dialogOpen = false;
      if (!(await drafts.confirmLeave())) return;
      creating = { kind: newKind, file: planned.file, template: planned.template, imported: imported !== null };
      router.replaceQuery({ file: undefined });
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "That could not be created.");
    } finally {
      planning = false;
    }
  }

  const needsName = $derived(newKind !== "memory");

  // Duplicate and rename share one dialog: both ask for a name.
  let acting = $state<{ mode: "duplicate" | "rename"; item: DocItem } | null>(null);
  let actingName = $state("");
  let actingScope = $state<ConfigScope>("user");
  let working = $state(false);
  const actingNoun = $derived(acting ? (labels[acting.item.kind]?.noun ?? "file") : "file");
  const actingScopes = $derived(acting ? scopesOf(acting.item.kind) : []);

  /** The name a document has on disk: its file, or for a skill its folder. */
  function diskName(item: DocItem): string {
    const parts = item.file.path.split(/[\\/]/).filter(Boolean);
    return item.kind === "skill" ? (parts.at(-2) ?? "") : (parts.at(-1) ?? "").replace(/\.md$/i, "");
  }

  function openAction(mode: "duplicate" | "rename", item: DocItem) {
    const current = diskName(item);
    actingName = mode === "duplicate" ? `${current.toLowerCase()}-copy` : current;
    const scopes = scopesOf(item.kind);
    actingScope = scopes.includes(item.scope) ? item.scope : (scopes[0] ?? "user");
    acting = { mode, item };
  }

  /** A folder copy that waits for a yes, with what the copy would let happen. */
  let copyAsks = $state<{ request: CopyDocArgs; warnings: string } | null>(null);

  /** False when nothing was copied or asked, so what was typed is kept. */
  async function copyFolder(request: CopyDocArgs): Promise<boolean> {
    const notice = toast.loading("Copying…");
    try {
      const copied = await backend.call("docs_copy_folder", request);
      toast.success(`Copied as "${request.name}", with all ${copied.files} files`, {
        id: notice,
        description: "Everything in the skill's folder was copied as one change.",
        action: { label: "Undo", onClick: () => void changes.undoBatch(copied.batch) },
      });
      // Said as soon as it is written: reading everything again takes longer
      // in WSL, so it is not waited for.
      void refreshAll().then(() => router.replaceQuery({ file: copied.file.path }));
      return true;
    } catch (error) {
      if (error instanceof BackendError && error.code === "CONFIRMATION_REQUIRED" && !request.confirmed) {
        toast.dismiss(notice);
        // Kept whole: one warning can run over several lines.
        copyAsks = { request: { ...request, confirmed: true }, warnings: error.detail ?? error.message };
        return true;
      }
      toast.error(error instanceof BackendError ? error.message : "That could not be copied.", { id: notice });
      return false;
    }
  }

  async function copyAnyway() {
    const asked = copyAsks;
    copyAsks = null;
    if (asked) await copyFolder(asked.request);
  }

  async function act() {
    if (!acting) return;
    const { mode, item } = acting;
    const target = { environment: session.environment, projectRoot: project?.path ?? null, kind: item.kind, source: item.file.path, name: actingName.trim() };
    working = true;
    // Moving a folder can take seconds in WSL; the outcome replaces this.
    let notice: string | number | undefined;
    try {
      if (mode === "duplicate") {
        const copy = await backend.call("docs_copy", { ...target, scope: actingScope });
        if (copy.otherFiles === 0) {
          // A single file opens unsaved, like a new document.
          creating = { kind: item.kind, file: copy.file, template: copy.text };
          router.replaceQuery({ file: undefined });
        } else {
          // A skill with other files in its folder is copied whole, at once.
          if (!(await copyFolder({ ...target, scope: actingScope }))) return;
        }
      } else {
        notice = toast.loading("Renaming…");
        const renamed = await backend.call("docs_rename", target);
        toast.success(`Renamed to "${target.name}"`, {
          id: notice,
          description: item.kind === "skill" ? "Every file in its folder moved with it; empty folders stay where they were. History keeps every step." : "History keeps the old file, so you can bring it back.",
          action: {
            label: "Undo",
            onClick: () => {
              void changes.undoBatch(renamed.batch).then((undone) => undone && router.replaceQuery({ file: item.file.path }));
            },
          },
        });
        void refreshAll().then(() => router.replaceQuery({ file: renamed.file.path }));
      }
      acting = null;
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : mode === "duplicate" ? "That could not be copied." : "That could not be renamed.", { id: notice });
    } finally {
      working = false;
    }
  }
</script>

<input bind:this={fileInput} type="file" accept=".md,.markdown,.txt,text/markdown,text/plain" hidden aria-label="File to import" onchange={importFile} />

<!-- Who a new document is for. A line each, so that a long project name has room. -->
{#snippet where(value: ConfigScope, choices: readonly ConfigScope[], onchange: (scope: ConfigScope) => void)}
  <RadioGroup {value} onValueChange={(next) => onchange(next as ConfigScope)} aria-label="Where" class="gap-1">
    {#each choices as scope (scope)}
      <div class="hover:bg-hover rounded-control flex items-center gap-2.5 px-2 py-1.5">
        <RadioGroupItem value={scope} id={`where-${scope}`} />
        <Label for={`where-${scope}`} class="min-w-0 flex-1 font-normal wrap-anywhere">{placeChoice(scope, project?.name ?? null)}</Label>
      </div>
    {/each}
  </RadioGroup>
{/snippet}

{#snippet notes()}
  {#each docs.data?.notes ?? [] as note (note)}
    {const memory = $derived(memoryNote(note))}
    {#if memory}
      <div class="text-fg-muted flex min-w-0 flex-col gap-1 text-xs">
        <p>Auto memory is read from</p>
        <MiddleEllipsis text={memory.folder} />
        {#if memory.after}<p class="wrap-anywhere">{memory.after}</p>{/if}
      </div>
    {:else}
      <p class="text-fg-muted text-xs break-words"><CodeText text={note} /></p>
    {/if}
  {/each}
{/snippet}

<Page {title} {description} split>
  {#snippet actions()}
    <!-- A page of one kind has its menu on the group, once there is something to list. -->
    {#if none}
      <RowMenu label={`More for ${only ? labels[only]?.plural.toLowerCase() : title.toLowerCase()}`} items={headActions} boxed />
    {/if}
  {/snippet}

  {#if docs.isPending}
    <SplitLoading label={`Loading ${title.toLowerCase()}`} />
  {:else if docs.error}
    <ErrorState message={docs.error.message} detail={docs.error.detail} onretry={() => docs.refetch()} />
  {:else if none}
    <div class="flex flex-col gap-3">
      <Card class="flex flex-col items-center gap-4 py-12 text-center">
        <p class="text-fg-muted max-w-[48ch]">No {title.toLowerCase()} yet: each one is a plain Markdown file you can also edit by hand.</p>
        <Button variant="outline" onclick={() => openDialog(kinds[0]!)}><Plus /> New {labels[kinds[0]!]?.noun}</Button>
      </Card>
      {#if (docs.data?.notes.length ?? 0) > 0}
        <div class="px-row-x flex flex-col gap-2">{@render notes()}</div>
      {/if}
    </div>
  {:else}
    <ListDetail chosen={selected !== null || showingNew} backLabel={`All ${title.toLowerCase()}`} onback={close}>
      {#snippet list()}
        <nav aria-label={title} class="gap-section flex min-w-0 flex-col">
          <div class="px-row-x flex flex-col gap-2">
            <div class="relative">
              <Search class="text-fg-icon size-icon-sm pointer-events-none absolute top-1/2 left-3 -translate-y-1/2" aria-hidden="true" />
              <Input type="search" aria-label="Search this list" placeholder="Search names and text" class="bg-surface pl-9" bind:value={search} />
            </div>
            {#if wanted && found.error}<p class="text-fg-muted text-xs" role="status">The search did not work, so everything is shown. {found.error.message}</p>{/if}
          </div>
          {#if nothingFound}
            <Card class="flex flex-col items-center gap-3 py-8 text-center">
              <p class="text-fg-muted max-w-full wrap-anywhere" role="status">Nothing matches "{wanted}".</p>
              <Button variant="outline" size="sm" onclick={() => (search = "")}>Clear search</Button>
            </Card>
          {/if}
          {#each nothingFound ? [] : kinds as kind (kind)}
            {const label = $derived(labels[kind])}
            {const members = $derived(shown.filter((item) => item.kind === kind))}
            {#snippet add()}
              <Button variant="outline" size="sm" aria-label={`New ${label?.noun}`} onclick={() => openDialog(kind)}><Plus /> New</Button>
              {@render more()}
            {/snippet}
            {#snippet more()}
              <RowMenu label={`More for ${label?.plural.toLowerCase()}`} items={importing(kind)} />
            {/snippet}
            <!-- The heading keeps to one line beside its buttons. -->
            <Section title={only ? `All ${label?.plural.toLowerCase()}` : label?.plural} count={members.length} aside={add} class="[&_h2]:whitespace-nowrap">
              {#if members.length === 0}
                <p class="text-fg-muted px-row-x py-row-y text-xs">{wanted ? "Nothing matches." : label?.hint}</p>
              {/if}
              {#each members as item (item.file.path)}
                {const broken = $derived(item.problems.filter((problem) => problem.level === "error").length)}
                <!-- A missing import is skipped and nothing else fails: a warning, as on the Overview. -->
                {const errors = $derived(broken + item.imports.filter((imported) => !imported.exists && !imported.elsewhere).length)}
                {const current = $derived(item.file.path === selectedPath)}
                {const own = $derived(item.owner === "user" || item.owner === "project")}
                <!-- Without words of its own, a second line would only repeat the level beside the name. -->
                {const about = $derived(item.description || item.note || (own ? "" : scopeMeta[item.scope].affects))}
                <!-- One ground for the entry and what is said under it. -->
                <div class={cn("flex flex-col overflow-hidden transition-colors", current ? "bg-selected" : "hover:bg-hover")}>
                  <!-- The level stands beside the name, as "Changed" does in a setting's row. -->
                  <button
                    type="button"
                    aria-current={current ? "true" : undefined}
                    onclick={() => select(item)}
                    class={cn("px-row-x py-row-y flex w-full items-center gap-x-3 rounded-[inherit] text-left -outline-offset-2", item.shadowedBy && "pb-2")}
                  >
                    <span class="flex min-w-0 flex-1 flex-col items-start">
                      <span class="flex w-full min-w-0 items-baseline gap-x-2">
                        <span class="text-fg min-w-0 truncate font-medium">{item.name}</span>
                        {#if !own}
                          <span class="text-fg-subtle text-caption whitespace-nowrap" title={ownerMeta[item.owner].why}>{ownerMeta[item.owner].label}</span>
                        {:else}
                          <span class="text-fg-subtle text-caption whitespace-nowrap" title={scopeMeta[item.scope].affects}>{placeWord[item.scope]}</span>
                        {/if}
                      </span>
                      {#if about}<span class="text-fg-muted mt-0.75 w-full truncate text-xs">{about}</span>{/if}
                      {#if errors > 0}
                        <span class="mt-1.5"><Chip tone={broken > 0 ? "danger" : "warning"}>{errors} {errors === 1 ? "problem" : "problems"}</Chip></span>
                      {/if}
                    </span>
                    {#if !side}<ChevronRight class="text-fg-icon size-icon shrink-0" aria-hidden="true" />{/if}
                  </button>
                  {#if item.shadowedBy}
                    {const winner = $derived(item.shadowedBy)}
                    {const used = $derived(items.find((other) => other.file.path === winner.path))}
                    <div class="px-row-x pb-row-y flex flex-col items-start gap-1">
                      <Chip tone="warning" class="items-baseline whitespace-normal" title={winner.why}>{replacedBy(item.kind, winner)}</Chip>
                      {#if used}
                        <button type="button" class="text-fg min-h-6 text-left text-xs underline" title={winner.why} aria-label={`Open ${used.name}, used instead of this ${label?.noun}`} onclick={() => select(used)}>
                          Open the one that is used
                        </button>
                      {/if}
                    </div>
                  {/if}
                </div>
              {/each}
            </Section>
          {/each}
          {#if (docs.data?.notes.length ?? 0) > 0}
            <div class="px-row-x flex flex-col gap-2">{@render notes()}</div>
          {/if}
        </nav>
      {/snippet}

      {#snippet detail()}
        {#if showingNew && creating}
          {#key creating.file.path}
            <DocumentEditor
              kind={creating.kind}
              file={creating.file}
              item={null}
              template={creating.template}
              imported={creating.imported}
              fields={fieldsFor(creating.kind)}
              noun={labels[creating.kind]?.noun ?? "file"}
              projectRoot={project?.path ?? null}
              onopen={() => undefined}
              onsaved={() => {
                const path = creating?.file.path;
                creating = null;
                // What was typed while saving stays with the file, so there is nothing to ask about.
                router.replaceQuery({ file: path }, { keepDrafts: true });
              }}
              ondeleted={() => (creating = null)}
            />
          {/key}
        {:else if selected}
          {#key selected.file.path}
            <DocumentEditor
              kind={selected.kind}
              file={selected.file}
              item={selected}
              fields={fieldsFor(selected.kind)}
              noun={labels[selected.kind]?.noun ?? "file"}
              projectRoot={project?.path ?? null}
              onopen={(path) => {
                const target = items.find((item) => item.file.path === path);
                if (target) void select(target);
              }}
              onsaved={() => undefined}
              ondeleted={() => router.replaceQuery({ file: undefined })}
              onduplicate={selected.kind === "memory" || selected.owner === "plugin" ? undefined : () => openAction("duplicate", selected)}
              onrename={selected.kind === "memory" || selected.owner === "plugin" ? undefined : () => openAction("rename", selected)}
              onsaveastemplate={(text) =>
                (savingTemplate = { kind: selected.kind, noun: labels[selected.kind]?.noun ?? "file", text, name: diskName(selected).toLowerCase().replace(/[^a-z0-9_-]+/g, "-") })}
            />
          {/key}
        {:else}
          <Card class="text-fg-muted py-12 text-center">Choose one from the list. Its settings and contents open here.</Card>
        {/if}
      {/snippet}
    </ListDetail>
  {/if}
</Page>

<Dialog bind:open={dialogOpen}>
  <DialogContent class="sm:max-w-md">
    <form
      class="flex flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void plan();
      }}
    >
      <DialogHeader>
        <DialogTitle>{imported ? "Import" : "New"} {labels[newKind]?.noun}</DialogTitle>
        <DialogDescription>
          {#if imported}
            "{imported.fileName}" opens for you to read. Nothing is written until you save it. Only import files from someone you trust: they tell Claude what to do.
          {:else}
            Nothing is written until you save it.
          {/if}
        </DialogDescription>
      </DialogHeader>
      <div class="flex flex-col gap-1.5">
        <Label>Where</Label>
        {#if scopesFor.length === 0}
          <p class="text-fg-muted">Choose a project to create one there.</p>
        {:else}
          {@render where(newScope, scopesFor, (scope) => (newScope = scope))}
        {/if}
      </div>
      {#if needsName}
        <div class="flex flex-col gap-1.5">
          <Label for="new-doc-name">Name</Label>
          <Input id="new-doc-name" bind:value={newName} placeholder="lowercase-with-hyphens" spellcheck={false} autocomplete="off" class="font-mono" />
          <p class="text-fg-muted text-xs">Lowercase letters, digits, hyphens and underscores. This becomes the file name.</p>
          {#if dialogOpen && scopesFor.length > 0}<NameWarnings kind={newKind} scope={newScope} name={newName} projectRoot={project?.path ?? null} />{/if}
        </div>
      {/if}
      {#if !imported}
        <TemplatePicker templates={templatesFor} noun={labels[newKind]?.noun ?? "file"} value={templateChoice} onchange={(next) => (templateChoice = next)} />
      {/if}
      <DialogFooter>
        <Button type="button" variant="outline" onclick={() => (dialogOpen = false)}>Cancel</Button>
        <Button type="submit" disabled={planning || scopesFor.length === 0 || (needsName && !newName.trim())}>Continue</Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>

<SaveTemplateDialog request={savingTemplate} existing={templates.data ?? []} onclose={() => (savingTemplate = null)} />

<Dialog open={acting !== null} onOpenChange={(open) => !open && (acting = null)}>
  <DialogContent class="sm:max-w-md">
    {#if acting}
      <form
        class="flex flex-col gap-4"
        onsubmit={(event) => {
          event.preventDefault();
          void act();
        }}
      >
        <DialogHeader>
          <DialogTitle>{acting.mode === "duplicate" ? "Duplicate" : "Rename"} the {actingNoun} "{acting.item.name}"</DialogTitle>
          <DialogDescription>
            {#if acting.mode === "duplicate" && acting.item.kind === "skill"}
              Everything in the skill's folder is copied. A skill that is only its main file opens for you to check before it is saved.
            {:else if acting.mode === "duplicate"}
              The copy opens for you to check. Nothing is written until you save it.
            {:else if acting.item.kind === "skill"}
              Every file in the skill's folder moves to a folder with the new name, and the name written in its main file changes too. Empty folders stay where they are. History keeps every step, so you can undo it.
            {:else}
              The file gets the new name, and so does the name written inside it. History keeps the old file.
            {/if}
          </DialogDescription>
        </DialogHeader>
        {#if acting.mode === "duplicate"}
          <div class="flex flex-col gap-1.5">
            <Label>Where</Label>
            {#if actingScopes.length === 0}
              <p class="text-fg-muted">Choose a project to make a copy there.</p>
            {:else}
              {@render where(actingScope, actingScopes, (scope) => (actingScope = scope))}
            {/if}
          </div>
        {/if}
        <div class="flex flex-col gap-1.5">
          <Label for="doc-action-name">{acting.mode === "duplicate" ? "Name of the copy" : "New name"}</Label>
          <Input id="doc-action-name" bind:value={actingName} placeholder="lowercase-with-hyphens" spellcheck={false} autocomplete="off" class="font-mono" />
          <p class="text-fg-muted text-xs">Lowercase letters, digits, hyphens and underscores. This becomes the file name.</p>
          <!-- A rename that keeps the name changes nothing; a copy under it makes a second one. -->
          {#if acting.mode === "duplicate" || actingName.trim() !== diskName(acting.item)}
            <NameWarnings
              kind={acting.item.kind}
              scope={acting.mode === "duplicate" ? actingScope : acting.item.scope}
              name={actingName}
              projectRoot={project?.path ?? null}
              source={acting.item.file.path}
              renaming={acting.mode === "rename"}
            />
          {/if}
        </div>
        <DialogFooter>
          <Button type="button" variant="outline" onclick={() => (acting = null)}>Cancel</Button>
          <Button type="submit" disabled={working || !actingName.trim() || (acting.mode === "duplicate" && actingScopes.length === 0)}>
            {acting.mode === "duplicate" ? "Continue" : "Rename"}
          </Button>
        </DialogFooter>
      </form>
    {/if}
  </DialogContent>
</Dialog>

<AlertDialog open={copyAsks !== null} onOpenChange={(open) => !open && (copyAsks = null)}>
  <!-- Asked by the app once the form is gone, so focus goes back to where that was opened from. -->
  <AlertDialogContent onCloseAutoFocus={returnFocus}>
    <AlertDialogHeader>
      <AlertDialogTitle>Copy the skill "{copyAsks?.request.name}"?</AlertDialogTitle>
      <AlertDialogDescription>
        <span class="block whitespace-pre-wrap break-words">{showHidden(copyAsks?.warnings ?? "")}</span>
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Do not copy</AlertDialogCancel>
      <AlertDialogAction onclick={copyAnyway}>Copy anyway</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
