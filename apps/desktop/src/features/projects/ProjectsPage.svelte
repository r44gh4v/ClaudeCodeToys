<script lang="ts">
  import ArrowUpDown from "@lucide/svelte/icons/arrow-up-down";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import { toast } from "svelte-sonner";
  import ArrangeList from "@/components/ArrangeList.svelte";
  import FailedRow from "@/components/FailedRow.svelte";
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
    DetailList,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    Input,
    Label,
    LoadingRows,
    Page,
    Row,
    RowMenu,
    type RowMenuItem,
    Section,
  } from "@/design-system";
  import { BackendError, type EnvironmentInfo, type Project, backend } from "@/lib/ipc";
  import { relativeTime } from "@/lib/format";
  import { inDesktopApp, pickFolder } from "@/lib/native";
  import { moveId, sortBySaved } from "@/lib/ordering";
  import { refresh, useCommand } from "@/lib/query";
  import { fileName, middle } from "@/lib/short-path";
  import { openProject, useEnvironmentStatus, useEnvironments, useProjects } from "@/stores/context.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { session } from "@/stores/session.svelte";
  import { distroOfShare, shareFolder } from "./wsl";

  const projects = useProjects();
  const environments = useEnvironments();
  const status = useEnvironmentStatus();

  // The order chosen here is kept per environment as a preference. Without
  // one the backend's order applies: favourites, then most recently used.
  const savedOrder = $derived(preferences.projectOrder[session.environment] ?? []);
  const ordered = $derived(sortBySaved(projects.data ?? [], (project) => project.id, savedOrder));
  let arranging = $state(false);

  function moveProject(id: string, step: -1 | 1) {
    preferences.setProjectOrder(
      session.environment,
      moveId(
        ordered.map((project) => project.id),
        id,
        step,
      ),
    );
  }
  const env = $derived(environments.data?.find((item) => item.id === session.environment));
  const discovered = useCommand("projects_discover", () => ({ environment: session.environment, refresh: false }));
  const candidates = $derived((discovered.data ?? []).filter((item) => !item.alreadyRegistered && item.exists));

  let path = $state("");
  let adding = $state(false);
  let removing = $state<Project | null>(null);
  // The name is only a label in this app. The folder is not renamed.
  let renaming = $state<Project | null>(null);
  let newName = $state("");
  async function rename() {
    const project = renaming;
    const name = newName.trim();
    if (!project || !name) return;
    renaming = null;
    if (name !== project.name) await update(project, { name });
  }

  function report(error: unknown, fallback: string) {
    toast.error(error instanceof BackendError ? error.message : fallback);
  }

  // A distribution's folder, typed or chosen while this computer is in use.
  let elsewhere = $state<{ there: EnvironmentInfo; folder: string } | null>(null);
  const offer = $derived(elsewhere && !env?.wsl && path.trim() === elsewhere.folder ? elsewhere : null);

  function distributionOf(folder: string): EnvironmentInfo | undefined {
    const named = env?.wsl ? undefined : distroOfShare(folder)?.toLowerCase();
    return named === undefined ? undefined : environments.data?.find((item) => item.wsl?.name.toLowerCase() === named);
  }

  async function addThere({ there, folder }: { there: EnvironmentInfo; folder: string }) {
    if (!(await drafts.confirmLeave())) return;
    session.setEnvironment(there.id);
    await add(folder, there);
  }

  /** `there` is the environment just switched to; otherwise the one in use. */
  async function add(target: string, there?: EnvironmentInfo) {
    const folder = target.trim();
    if (!folder) return;
    const distribution = there ? undefined : distributionOf(folder);
    elsewhere = distribution ? { there: distribution, folder } : null;
    if (distribution) {
      path = folder;
      return;
    }
    adding = true;
    try {
      const project = await backend.call("projects_add", { environment: there?.id ?? session.environment, path: folder, name: null });
      await refresh("projects_list", "projects_discover");
      if (await drafts.confirmLeave()) openProject(project.id);
      path = "";
      toast.success(`Added ${project.name}`, { description: "It is now the active project." });
    } catch (error) {
      report(error, "The project could not be added.");
    } finally {
      adding = false;
    }
  }

  let browsing = $state(false);

  /** For a distribution the dialog opens in its home folder. */
  async function startFolder(): Promise<string | undefined> {
    if (!env?.wsl) return undefined;
    const distro = env.wsl.name;
    // The list has no home folder until the distribution has been looked at: wait for that look.
    const home = env.home || status.data?.environment.home || (await status.refetch()).data?.environment.home;
    return shareFolder(distro, home ?? "");
  }

  async function browse() {
    const chosenFor = session.environment;
    browsing = true;
    try {
      const start = await startFolder();
      // Another environment was chosen while waiting: this folder is no longer wanted.
      if (session.environment !== chosenFor) return;
      const folder = await pickFolder("Choose a project folder", start);
      if (folder) await add(folder);
    } finally {
      browsing = false;
    }
  }

  async function update(project: Project, change: { name?: string; favorite?: boolean }) {
    try {
      await backend.call("projects_update", { id: project.id, name: change.name ?? null, favorite: change.favorite ?? null, touch: false });
      await refresh("projects_list");
    } catch (error) {
      report(error, "The project could not be updated.");
    }
  }

  async function remove(project: Project) {
    if (session.projectId === project.id && !(await drafts.confirmLeave())) {
      removing = null;
      return;
    }
    try {
      await backend.call("projects_remove", { id: project.id });
      if (session.projectId === project.id) session.setProject(null);
      if (savedOrder.includes(project.id)) {
        preferences.setProjectOrder(
          session.environment,
          savedOrder.filter((id) => id !== project.id),
        );
      }
      await refresh("projects_list", "projects_discover");
      toast.success(`Removed ${project.name} from the list`, { description: "Its files were not touched." });
    } catch (error) {
      report(error, "The project could not be removed.");
    } finally {
      removing = null;
    }
  }

  /** Windows cannot start a `.cmd`, which is how npm installs Claude Code, in such a folder. */
  const onNetworkShare = (folder: string) => env?.pathStyle === "windows" && /^[\\/]{2}/.test(folder);

  async function select(project: Project) {
    if (await drafts.confirmLeave()) openProject(project.id);
  }

  function reveal(project: Project) {
    backend.call("reveal_path", { environment: project.environment, path: project.path }).catch((error) => report(error, "The folder could not be opened."));
  }

  /** What is used seldom, in the "..." menu of a project's row. */
  function actionsFor(project: Project): RowMenuItem[] {
    return [
      { label: project.favorite ? "Remove from favourites" : "Add to favourites", onselect: () => void update(project, { favorite: !project.favorite }) },
      { label: "Show in the file manager", onselect: () => reveal(project), unavailable: project.exists ? undefined : "The folder was not found." },
      {
        label: "Rename",
        onselect: () => {
          newName = project.name;
          renaming = project;
        },
      },
      { label: "Remove from the list", onselect: () => (removing = project), danger: true },
    ];
  }

  /** What a project's folder holds. */
  const holds = (project: Project) => [project.hasClaudeDir && ".claude", project.hasClaudeMd && "CLAUDE.md", project.hasMcpJson && ".mcp.json"].filter(Boolean).join(", ");
</script>

<Page title="Projects" description="Folders you use Claude Code in.">
  <Section
    title="Add a project"
    description={env?.wsl ? `${inDesktopApp() ? "Browse to the folder, or type" : "Type"} its path as it appears inside ${env.wsl.name}, for example /home/you/app.` : undefined}
    plain
  >
    <Card>
      <form
        class="flex flex-wrap gap-2"
        onsubmit={(event) => {
          event.preventDefault();
          void add(path);
        }}
      >
        <Input bind:value={path} aria-label="Project folder path" placeholder={env?.pathStyle === "windows" ? "C:\\Users\\you\\code\\app" : "/home/you/code/app"} class="min-w-48 flex-1 font-mono text-xs" spellcheck={false} />
        {#if inDesktopApp()}
          <Button type="button" variant="outline" onclick={browse} disabled={adding || browsing}><FolderOpen /> Browse…</Button>
        {/if}
        <Button type="submit" disabled={adding || !path.trim()}><FolderPlus /> Add</Button>
      </form>
      {#if offer}
        <div role="status" class="border-line-subtle mt-3 flex flex-wrap items-center gap-x-8 gap-y-2 border-t-[length:var(--border-w)] pt-3">
          <div class="min-w-0 flex-1 basis-60">
            <div class="text-fg font-medium">That folder is inside {offer.there.label}</div>
            <p class="text-fg-muted mt-0.75 text-xs">Claude Code works with it there, so it belongs to that environment.</p>
          </div>
          <Button variant="outline" disabled={adding} onclick={() => addThere(offer)}>Add it in {offer.there.label}</Button>
        </div>
      {/if}
    </Card>
  </Section>

  <Section
    title="Your projects"
    count={ordered.length > 0 ? ordered.length : undefined}
    description={ordered.length < 2
      ? undefined
      : arranging
        ? "Move a project up or down. Projects you add later go at the end."
        : savedOrder.length > 0
          ? "In the order you chose. Projects you add later go at the end."
          : "Favourites first, then the ones you used most recently."}
    plain={projects.isPending}
  >
    {#snippet aside()}
      {#if arranging}
        {#if savedOrder.length > 0}
          <Button variant="ghost" onclick={() => preferences.setProjectOrder(session.environment, [])}>Use the automatic order</Button>
        {/if}
        <Button onclick={() => (arranging = false)}>Done</Button>
      {:else if ordered.length > 1}
        <Button variant="outline" onclick={() => (arranging = true)}><ArrowUpDown /> Change order</Button>
      {/if}
    {/snippet}
    {#if projects.isPending}
      <LoadingRows rows={2} label="Loading projects" />
    {:else if projects.error}
      <FailedRow title={projects.error.message} detail={projects.error.detail} onretry={() => projects.refetch()} />
    {:else if (projects.data ?? []).length === 0}
      <Row title="No projects yet" description="Add a folder above." />
    {:else if arranging}
      <ArrangeList
        items={ordered.map((project) => ({ id: project.id, title: project.name, code: middle(project.path) }))}
        label="Your projects, in order"
        onmove={moveProject}
        roomy
      />
    {:else}
      {#each ordered as project (project.id)}
        {const active = $derived(project.id === session.projectId)}
        {const held = $derived(holds(project))}
        {const short = $derived(middle(project.path))}
        {#snippet about()}
          <DetailList compact>
            {#if short !== project.path}
              <dt>Folder</dt>
              <dd><code class="wrap-anywhere">{project.path}</code></dd>
            {/if}
            {#if held}
              <dt>Holds</dt>
              <dd>{held}</dd>
            {/if}
            {#if project.lastOpenedAt}
              <dt>Opened</dt>
              <dd>{relativeTime(project.lastOpenedAt)}</dd>
            {/if}
          </DetailList>
        {/snippet}
        <div title={project.path} class="*:rounded-[inherit]">
          <Row title={project.name} code={short} details={held || project.lastOpenedAt || short !== project.path ? about : undefined}>
            {#snippet titleAside()}{#if project.favorite}Favourite{/if}{/snippet}
            {#snippet control()}
              {#if !project.exists}<Chip tone="danger" title="The folder was moved or deleted">Folder not found</Chip>{/if}
              {#if active}<Chip tone="success">Active</Chip>{:else if project.exists}
                <Button variant="outline" onclick={() => select(project)}>Use</Button>
              {/if}
            {/snippet}
            {#snippet menu()}<RowMenu label={`More for ${project.name}`} items={actionsFor(project)} />{/snippet}
            {#snippet below()}
              {#if onNetworkShare(project.path)}
                <p class="text-warning-fg text-xs">On a network share. If Claude Code was installed with npm, its commands cannot run here: connect the share as a drive letter and add that folder instead.</p>
              {/if}
            {/snippet}
          </Row>
        </div>
      {/each}
    {/if}
  </Section>

  {#if discovered.isPending}
    <LoadingRows rows={1} label="Looking for folders Claude Code has been used in" />
  {:else if discovered.error}
    <Section title="Found in Claude Code's records">
      <FailedRow title="Folders could not be suggested" message={discovered.error.message} detail={discovered.error.detail} onretry={() => discovered.refetch()} />
    </Section>
  {:else if candidates.length > 0}
    <Section title="Found in Claude Code's records" count={candidates.length} description="Folders Claude Code has been used in. Add the ones you want to manage here.">
      {#each candidates as candidate (candidate.path)}
        <div title={candidate.path} class="*:rounded-[inherit]">
          <Row title={fileName(candidate.path) || candidate.path} code={middle(candidate.path)}>
            {#snippet control()}
              <Button variant="outline" disabled={adding} onclick={() => add(candidate.path)}>Add</Button>
            {/snippet}
          </Row>
        </div>
      {/each}
    </Section>
  {/if}
</Page>

<Dialog open={renaming !== null} onOpenChange={(open) => !open && (renaming = null)}>
  <DialogContent class="sm:max-w-md">
    <form
      class="flex flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void rename();
      }}
    >
      <DialogHeader>
        <DialogTitle>Rename the project "{renaming?.name}"</DialogTitle>
        <DialogDescription>This changes the name shown in ClaudeCodeToys. The folder keeps its name and nothing in it is touched.</DialogDescription>
      </DialogHeader>
      <div class="flex flex-col gap-1.5">
        <Label for="project-name">Name</Label>
        <Input id="project-name" bind:value={newName} autocomplete="off" />
      </div>
      <DialogFooter>
        <Button type="button" variant="outline" onclick={() => (renaming = null)}>Cancel</Button>
        <Button type="submit" disabled={!newName.trim()}>Rename</Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>

<AlertDialog open={removing !== null} onOpenChange={(open) => !open && (removing = null)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Remove {removing?.name} from the list?</AlertDialogTitle>
      <AlertDialogDescription>
        This only forgets the project in ClaudeCodeToys. The folder and everything in it stay exactly as they are.
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep it</AlertDialogCancel>
      <AlertDialogAction onclick={() => removing && remove(removing)}>Remove from list</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
