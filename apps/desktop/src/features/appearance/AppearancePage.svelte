<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import Plus from "@lucide/svelte/icons/plus";
  import Settings from "@lucide/svelte/icons/settings";
  import Upload from "@lucide/svelte/icons/upload";
  import { onMount } from "svelte";
  import { toast } from "svelte-sonner";
  import {
    Button,
    CopyButton,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    Input,
    Label,
    Page,
    Row,
    Section,
    Segmented,
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
  } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { BackendError, type UserTheme, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { radioKeys } from "@/lib/radio-keys";
  import { router } from "@/navigation/router.svelte";
  import { welcome } from "@/stores/welcome.svelte";
  import { type Density, type ModePreference, type Motion, appearance } from "@/themes/appearance.svelte";
  import { USER_PREFIX, isUserThemeId, userThemes } from "@/themes/user.svelte";
  import AboutData from "./AboutData.svelte";
  import ThemeEditor from "./ThemeEditor.svelte";
  import YourThemes from "./YourThemes.svelte";

  // A theme folder copied in, or edited by hand, while the app runs shows up when the page opens;
  // an editor then starts from what is on disk rather than from what was read at start-up.
  onMount(() => {
    void appearance.refreshUserThemes().catch(() => undefined);
  });

  const info = useCommand("app_info", () => null, { staleTime: Infinity });

  const modeOptions: { value: ModePreference; label: string }[] = [
    { value: "system", label: "Match system" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];
  const densityOptions: { value: Density; label: string }[] = [
    { value: "comfortable", label: "Comfortable" },
    { value: "compact", label: "Compact" },
  ];
  const motionOptions: { value: Motion; label: string }[] = [
    { value: "full", label: "On" },
    { value: "reduced", label: "Reduced" },
  ];

  // One Tab stop for the set of themes, on the chosen one, and the arrow keys within it.
  const themeIds = $derived(appearance.available.map((theme) => theme.id));
  const themeStop = $derived(themeIds.includes(appearance.settings.theme) ? appearance.settings.theme : themeIds[0]);
  const themeKeys = (event: KeyboardEvent) => radioKeys(event, themeIds, appearance.settings.theme, (theme) => appearance.update({ theme }));

  const report = (error: unknown, fallback: string) => toast.error(error instanceof BackendError ? error.message : fallback);

  // The editor takes the page's place while a theme is being edited.
  const editingId = $derived(router.location.query.edit ?? null);
  const editing = $derived(editingId ? userThemes.usable.find((theme) => theme.id === editingId) : undefined);
  const edit = (theme: UserTheme) => router.replaceQuery({ edit: theme.id });

  // A new theme starts as a copy of one that exists.
  let creating = $state(false);
  let newName = $state("");
  let source = $state("");
  let busy = $state(false);
  const sourceTheme = $derived(appearance.available.find((theme) => theme.id === source));

  function openCreate() {
    newName = "";
    source = appearance.current.id;
    creating = true;
  }

  async function create() {
    const from = sourceTheme;
    if (!from) return;
    busy = true;
    try {
      const theme = await backend.call("themes_save", {
        id: null,
        name: newName.trim(),
        description: `Started from ${from.name}.`,
        modes: [...from.modes],
        tokens: from.modes.map((mode) => ({ mode, tokens: userThemes.tokensOf(from.id, mode) })),
      });
      await appearance.refreshUserThemes();
      appearance.update({ theme: `${USER_PREFIX}${theme.id}` });
      creating = false;
      edit(theme);
      toast.success(`Created "${theme.name}"`, { description: "It is in use now. Change what you like, then save." });
    } catch (error) {
      report(error, "The theme could not be created.");
    } finally {
      busy = false;
    }
  }

  // Import: the chosen file is read here and checked by the backend, which adds it as a new theme.
  let fileInput = $state<HTMLInputElement | null>(null);
  async function importFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    // Cleared so that choosing the same file again is noticed.
    input.value = "";
    if (!file) return;
    if (file.size > 128 * 1024) {
      toast.error("That file is too large to be a theme.");
      return;
    }
    try {
      const imported = await backend.call("themes_import", { text: await file.text() });
      await appearance.refreshUserThemes();
      toast.success(`Added the theme "${imported.theme.name}"`, { description: [...imported.notes, "Choose it under Theme to use it."].join(" ") });
    } catch (error) {
      report(error, "That file could not be read as a theme.");
    }
  }

  /** Opens the releases page in the browser; the address is shown if that fails, so it can be typed in. */
  function openReleases(url: string) {
    backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: `The releases page is at ${url}` }));
  }
</script>

{#snippet releasesLink()}
  {#if info.data?.install.releasesUrl}
    {const url = $derived(info.data.install.releasesUrl)}
    <Button variant="outline" size="sm" onclick={() => openReleases(url)}>Releases page <ExternalLink /></Button>
  {/if}
{/snippet}

{#if editing}
  {#key editing.id}
    <ThemeEditor theme={editing} tokens={userThemes.tokens} onclose={() => router.replaceQuery({ edit: undefined })} />
  {/key}
{:else}
  <Page title="Appearance" description="Change how ClaudeCodeToys looks. None of this affects Claude Code itself.">
    {#snippet actions()}
      <Button variant="ghost" size="sm" onclick={() => router.navigate("preferences")}><Settings /> Shortcuts and layout</Button>
    {/snippet}
    <Section title="Theme" description="Each theme changes colour, type, shape and motion together." plain>
      {#snippet aside()}
        <Button variant="outline" size="sm" onclick={() => fileInput?.click()} title="Add a theme from a file someone shared with you"><Upload /> Import</Button>
        <input bind:this={fileInput} type="file" accept=".json,application/json" hidden aria-label="Theme file to import" onchange={importFile} />
        <Button size="sm" onclick={openCreate}><Plus /> New theme</Button>
      {/snippet}
      <div role="radiogroup" aria-label="Theme" tabindex="-1" onkeydown={themeKeys} class="grid grid-cols-2 gap-4 lg:grid-cols-4">
        {#each appearance.available as theme (theme.id)}
          {const selected = $derived(appearance.settings.theme === theme.id)}
          {const previewMode = $derived(theme.modes.includes(appearance.resolvedMode) ? appearance.resolvedMode : theme.defaultMode)}
          <button
            type="button"
            role="radio"
            aria-checked={selected}
            tabindex={theme.id === themeStop ? 0 : -1}
            onclick={() => appearance.update({ theme: theme.id })}
            class={cn(
              "group rounded-surface flex flex-col gap-2.5 p-1.5 text-left transition-colors",
              selected ? "bg-selected" : "hover:bg-hover",
            )}
          >
            <!-- A live miniature: this element carries the theme's own tokens. -->
            <div
              data-theme={theme.id}
              data-mode={previewMode}
              aria-hidden="true"
              class="bg-app text-fg rounded-control border-line flex h-28 w-full gap-2 overflow-hidden border-[length:var(--border-w)] p-2 font-sans"
            >
              <div class="flex w-8 shrink-0 flex-col gap-1 pt-0.5">
                <span class="bg-brand h-1.5 w-5 rounded-xs"></span>
                <span class="bg-line-strong h-1 w-7 rounded-xs opacity-60"></span>
                <span class="bg-line-strong h-1 w-5 rounded-xs opacity-60"></span>
                <span class="bg-line-strong h-1 w-6 rounded-xs opacity-60"></span>
              </div>
              <div class="bg-surface rounded-control shadow-raised border-line flex min-w-0 flex-1 flex-col gap-1.5 border-[length:var(--border-w)] p-2">
                <span class="font-display text-[11px] leading-none font-semibold">Aa</span>
                <span class="bg-fg-subtle h-1 w-4/5 rounded-xs opacity-50"></span>
                <span class="bg-fg-subtle h-1 w-3/5 rounded-xs opacity-50"></span>
                <div class="mt-auto flex items-center gap-1">
                  <span class="bg-brand rounded-control h-3.5 w-9"></span>
                  <span class="bg-scope-user size-1.5 rounded-full"></span>
                  <span class="bg-scope-project size-1.5 rounded-full"></span>
                  <span class="bg-scope-local size-1.5 rounded-full"></span>
                  <span class="bg-scope-managed size-1.5 rounded-full"></span>
                </div>
              </div>
            </div>
            <div class="px-1 pb-1">
              <div class="text-fg flex items-center gap-1.5 font-medium">
                <span class="min-w-0 truncate">{theme.name}</span>
                {#if selected}<Check class="text-brand-fg size-3.5 shrink-0" />{/if}
                {#if isUserThemeId(theme.id)}<span class="text-fg-muted ml-auto text-xs font-normal">Yours</span>{/if}
              </div>
              <p class="text-fg-muted mt-0.5 text-xs">{theme.description}</p>
            </div>
          </button>
        {/each}
      </div>
    </Section>

    {#if userThemes.all.length > 0}
      <YourThemes onedit={edit} />
    {/if}

    <Section title="Display">
      <Row title="Light or dark" description="Match system follows your operating system setting.">
        {#snippet control()}
          <Segmented label="Light or dark" value={appearance.settings.mode} options={modeOptions} onchange={(mode) => appearance.update({ mode })} />
        {/snippet}
      </Row>
      <Row title="Density" description="Compact fits more on screen by tightening spacing.">
        {#snippet control()}
          <Segmented label="Density" value={appearance.settings.density} options={densityOptions} onchange={(density) => appearance.update({ density })} />
        {/snippet}
      </Row>
      <Row title="Animation" description="Reduced keeps colour changes and removes movement. Your system setting for reduced motion is always respected.">
        {#snippet control()}
          <Segmented label="Animation" value={appearance.settings.motion} options={motionOptions} onchange={(motion) => appearance.update({ motion })} />
        {/snippet}
      </Row>
    </Section>

    <Section title="About">
      <Row title="ClaudeCodeToys" description="An independent toolbox for Claude Code. Not made, endorsed or supported by Anthropic. Claude and Claude Code are Anthropic's names.">
        {#snippet control()}
          <span class="text-fg-muted font-mono text-xs tabular-nums">{info.data?.version ?? "…"}</span>
        {/snippet}
      </Row>
      {#if info.data}
        <Row title="Installed from" description="How this copy of ClaudeCodeToys came onto this computer.">
          {#snippet control()}
            <span class="text-fg-muted text-xs">{info.data.install.label}</span>
          {/snippet}
        </Row>
        <Row title="Updates" description={info.data.install.updateNote} control={info.data.install.releasesUrl ? releasesLink : undefined} />
        <AboutData />
        <Row title="Logs" description="Useful when reporting a problem. Logs never contain file contents or secrets.">
          {#snippet meta()}
            <code class="text-fg-muted text-xs break-all">{info.data.logDir}</code>
          {/snippet}
          {#snippet control()}
            <CopyButton text={info.data.logDir} ariaLabel="Copy the log folder path" />
          {/snippet}
        </Row>
        <Row title="Welcome" description="The short introduction shown the first time the app runs.">
          {#snippet control()}
            <Button variant="outline" size="sm" onclick={() => welcome.show()}>Show it again</Button>
          {/snippet}
        </Row>
        {#if info.data.debugBuild}
          <Row title="Connection" description="How this window reaches the backend. Development builds only.">
            {#snippet control()}
              <span class="text-fg-muted font-mono text-xs">{backend.kind}</span>
            {/snippet}
          </Row>
        {/if}
      {/if}
    </Section>
  </Page>
{/if}

<Dialog open={creating} onOpenChange={(open) => (creating = open)}>
  <DialogContent class="sm:max-w-md">
    <form
      class="flex flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void create();
      }}
    >
      <DialogHeader>
        <DialogTitle>New theme</DialogTitle>
        <DialogDescription>It starts as a copy of a theme you choose, and you change it from there. Nothing in a theme can run.</DialogDescription>
      </DialogHeader>
      <div class="flex flex-col gap-1.5">
        <Label for="new-theme-name">Name</Label>
        <Input id="new-theme-name" bind:value={newName} maxlength={60} autocomplete="off" placeholder="My theme" />
      </div>
      <div class="flex flex-col gap-1.5">
        <Label for="new-theme-source">Start from</Label>
        <Select type="single" value={source} onValueChange={(next) => (source = next)}>
          <SelectTrigger id="new-theme-source" class="w-full">{sourceTheme?.name ?? "Choose a theme"}</SelectTrigger>
          <SelectContent>
            {#each appearance.available as theme (theme.id)}
              <SelectItem value={theme.id} label={theme.name}>{theme.name}</SelectItem>
            {/each}
          </SelectContent>
        </Select>
        <p class="text-fg-muted text-xs">Its colours, type, shape and motion are copied, in each mode it has.</p>
      </div>
      <DialogFooter>
        <Button type="button" variant="outline" onclick={() => (creating = false)}>Cancel</Button>
        <Button type="submit" disabled={busy || !newName.trim() || !sourceTheme}>Create theme</Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>
