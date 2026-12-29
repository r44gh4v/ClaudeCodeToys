<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Search from "@lucide/svelte/icons/search";
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import BrokenFile from "@/components/BrokenFile.svelte";
  import LevelSentence from "@/components/LevelSentence.svelte";
  import RawFileEditor from "@/components/RawFileEditor.svelte";
  import { useAnswerStyles } from "@/components/settings/answerStyles.svelte";
  import ReadError from "@/components/settings/ReadError.svelte";
  import { ownWords } from "@/components/levels";
  import { editorKind } from "@/components/value/describe";
  import { Button, Card, Chip, EmptyState, Input, LoadingRows, Notice, Page, Row, RowMenu, type RowMenuItem, Section, Switch } from "@/design-system";
  import type { JsonEdit, JsonValue } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { useEnvironmentStatus, useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import SettingRow from "@/components/settings/SettingRow.svelte";
  import {
    type ScopeView,
    type SettingItem,
    brokenFiles,
    buildItems,
    categorySlug,
    categoryTitle,
    compareCategories,
    credentialSummary,
    globalRows,
    isOrganisationOnly,
    layerFor,
    matchesSearch,
    outdatedSettings,
    resetEdits,
    sortSettings,
    splitCategories,
  } from "@/components/settings/model";
  import CategoryFold from "./CategoryFold.svelte";
  import CompareScopes from "./CompareScopes.svelte";
  import GlobalSettings from "./GlobalSettings.svelte";

  const GLOBAL_TITLE = "Kept by Claude Code itself";
  const GLOBAL_ABOUT = "These live in ~/.claude.json. Change them with /config inside Claude Code.";

  const projects = useProjects();
  const status = useEnvironmentStatus();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));

  const overview = useCommand(
    "settings_overview",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending },
  );
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting", "env-var"] }), { staleTime: 5 * 60_000 });
  // A query tells a page about changes only in what the page has already read. The failure is read
  // from the start, or one that comes before the rows are drawn is never shown.
  $effect.pre(() => void registry.error);
  // The first look at an installation can take most of a minute in WSL, and
  // adds no setting, so the page does not wait for it.
  const bundled = useCommand("registry_bundled", () => ({ environment: session.environment, kinds: ["setting", "env-var"] }), {
    enabled: () => registry.data === undefined,
  });
  const known = $derived(registry.data ?? bundled.data);
  const variables = $derived((known?.entries ?? []).filter((entry) => entry.kind === "env-var").map((entry) => ({ name: entry.name, description: entry.description })));
  const styles = useAnswerStyles();

  // The view is kept in the address so links and the palette can target it.
  const query = $derived(router.location.query);
  const scope = $derived.by((): ScopeView => {
    const wanted = query.scope;
    if (wanted === "effective" || wanted === "managed" || wanted === "user") return wanted;
    if ((wanted === "project" || wanted === "local") && project) return wanted;
    return "user";
  });
  const comparing = $derived(query.view === "compare");
  const view = $derived(query.view === "raw" && scope !== "effective" ? "raw" : "form");
  // The comparison shows every file, so it names every one it cannot read.
  const unread = $derived(overview.data ? brokenFiles(overview.data, comparing ? "effective" : scope) : []);
  // A level whose file cannot be read has no list: nothing is known to be set or not.
  const unknown = $derived(!comparing && view === "form" && scope !== "effective" && unread.length > 0);
  const listing = $derived(view === "form" && !comparing);
  const focusKey = $derived(query.key ?? null);

  // Each new filter can draw hundreds of rows, so it waits for a pause in the typing.
  let typed = $state("");
  let search = $state("");
  $effect(() => {
    const next = typed;
    const timer = setTimeout(() => (search = next), 150);
    return () => clearTimeout(timer);
  });
  let onlySet = $state(false);
  const filtering = $derived(search.trim() !== "" || onlySet);
  // The linked setting once the link has been let go of. It stays in the list,
  // so that choosing another level does not take it away.
  let pinned = $state<string | null>(null);

  // Organisation settings can be several files, merged in order.
  const managedFiles = $derived(overview.data?.layers.filter((item) => item.scope === "managed" && item.exists) ?? []);
  const layer = $derived(overview.data ? layerFor(overview.data, scope) : undefined);
  const editable = $derived(scope !== "effective" && scope !== "managed" && (layer?.writable ?? false) && !layer?.parseProblem);

  // The text view shows the file as written and cannot mask it, so a file
  // holding credentials is shown only after the user asks, or stays shown when
  // they save into it from here (the editor then judges what the file holds).
  // Either holds only while that file stays on screen in this view.
  let revealed = $state<string | null>(null);
  let savedHere = $state<string | null>(null);
  const files = $derived(scope === "managed" && managedFiles.length > 0 ? managedFiles : layer ? [layer] : []);
  const secretKeys = $derived(files.flatMap((item) => item.secretKeys));
  const layerKey = $derived(layer ? `${layer.file.environment} ${files.map((item) => item.file.path).join(" ")}` : null);
  // A file that does not parse has no known credentials: the backend finds them in the parsed
  // value, so for such a file the answer "none" would only mean "not looked for".
  const unreadable = $derived(files.some((item) => (item.parseProblem ?? null) !== null));
  const showRaw = $derived((!unreadable && (secretKeys.length === 0 || savedHere === layerKey)) || (layerKey !== null && revealed === layerKey));
  // Forgotten however the file is left: the two switches here, a project or
  // environment change, or a link that changes the address.
  const onScreen = $derived(view === "raw" ? layerKey : null);
  $effect(() => {
    void onScreen;
    revealed = null;
    savedHere = null;
  });

  const items = $derived(
    overview.data && known
      ? buildItems(known.entries, overview.data, scope).map((item) =>
          item.key === "env" ? { ...item, alsoFoundBy: variables.flatMap((variable) => [variable.name, variable.description]) } : item,
        )
      : [],
  );

  const isSet = (item: SettingItem) => (scope === "effective" ? item.effective !== undefined : item.here !== undefined);

  const visible = $derived(
    items.filter((item) => {
      if (item.key === focusKey || (item.key === pinned && !filtering)) return true;
      if (!matchesSearch(item, search)) return false;
      if (onlySet) return isSet(item);
      // Advanced settings stay out of the way unless asked for, searched for or already set.
      return session.advanced || search.trim() !== "" || isSet(item) || !(item.entry?.advanced ?? true);
    }),
  );

  const groups = $derived.by(() => {
    // A local accumulator, rebuilt on every run and never observed, so a plain Map is right.
    // (Map.groupBy would be shorter but is newer than the oldest WebKitGTK the app must run on.)
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const byCategory = new Map<string, SettingItem[]>();
    for (const item of visible) {
      const list = byCategory.get(item.category) ?? [];
      list.push(item);
      byCategory.set(item.category, list);
    }
    return [...byCategory.entries()]
      .map(([category, members]) => [category, sortSettings(members, search)] as const)
      .sort(([a], [b]) => compareCategories(a, b));
  });
  // A search or "Only what is set" shows everything it matches, unfolded.
  const shown = $derived(filtering ? { open: groups, folded: [] } : splitCategories(groups));

  const globals = $derived(
    (scope === "user" || scope === "effective") && overview.data
      ? globalRows(known?.entries ?? [], overview.data.globalValues, { search, onlySet, focusKey })
      : [],
  );
  // The settings Claude Code keeps in its own file, where that file cannot be read.
  const globalUnread = $derived((scope === "user" || scope === "effective") && overview.data?.globalValues === null);

  /** Said once for a group that only an organisation can set, instead of on every row. */
  const organisationNote = (members: readonly SettingItem[]) =>
    scope !== "managed" && scope !== "effective" && members.every((item) => isOrganisationOnly(item.entry)) ? "Only your organisation can set these." : undefined;

  const hiddenAdvanced = $derived(session.advanced || filtering ? 0 : items.length - visible.length);

  // Which folded categories are open is part of the address. A linked setting
  // opens the one it is in.
  const openSlugs = $derived(new Set((query.open ?? "").split(",").filter(Boolean)));
  const linkedSlug = $derived.by(() => {
    if (focusKey === null) return null;
    const item = items.find((candidate) => candidate.key === focusKey);
    if (item) return categorySlug(item.category);
    return globals.some((entry) => entry.name === focusKey) ? categorySlug(GLOBAL_TITLE) : null;
  });
  const isOpen = (category: string) => openSlugs.has(categorySlug(category)) || linkedSlug === categorySlug(category);
  const listed = (slugs: readonly string[]) => [...new Set(slugs)].join(",") || undefined;

  function toggle(category: string) {
    const slug = categorySlug(category);
    if (!isOpen(category)) return router.replaceQuery({ open: listed([...openSlugs, slug]) });
    // Closing the fold that holds the linked setting lets go of the link.
    router.replaceQuery({ open: listed([...openSlugs].filter((other) => other !== slug)), ...(linkedSlug === slug ? { key: undefined } : {}) });
  }

  /**
   * What to write in the address once the person does something on the page: the
   * linked setting has been arrived at, so it stops pulling the page to itself,
   * and its category stays open.
   */
  function arrived(): Record<string, string | undefined> {
    // Before the settings are read, the linked one has no category yet: keep the link.
    if (focusKey === null || items.length === 0) return {};
    pinned = focusKey;
    return { key: undefined, open: listed(linkedSlug ? [...openSlugs, linkedSlug] : [...openSlugs]) };
  }
  const letGo = () => {
    if (focusKey !== null) router.replaceQuery(arrived());
  };

  let searchBox = $state<HTMLInputElement | null>(null);
  function clearSearch() {
    typed = "";
    search = "";
    letGo();
    searchBox?.focus();
  }

  function showAll() {
    typed = "";
    search = "";
    onlySet = false;
  }

  async function change(item: SettingItem, value: JsonValue | undefined) {
    if (!layer) return false;
    const edit: JsonEdit = value === undefined ? { op: "remove", path: item.path } : { op: "set", path: item.path, value };
    return changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [edit] } },
      {
        feature: "settings",
        summary: value === undefined ? `Removed "${item.title}" from ${ownWords(layer.scope, project?.name ?? null)}` : `Changed "${item.title}"`,
        // A value typed as JSON stays in its box.
        keepsText: editorKind(item.entry?.value, item.entry?.understood ?? false) === "json",
      },
    );
  }

  const outdated = $derived(editable && overview.data ? outdatedSettings(items, overview.data, scope, status.data?.activeVersion ?? null) : []);

  /**
   * Several removals or moves in one file, shown together and saved as one
   * change. A reset names what it does, also when it lowers protection.
   */
  function batch(edits: JsonEdit[], summary: string, confirmLabel: string, question?: string, under?: string) {
    if (!layer || edits.length === 0) return;
    void changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits } },
      { feature: "settings", summary, review: true, confirmLabel, question, under },
    );
  }

  /** Why nothing can be reset now. */
  const noReset = $derived(
    scope === "effective"
      ? "Choose one file first. This view is all of them together."
      : !editable
        ? "This file cannot be changed here."
        : resetEdits(items).length === 0
          ? "Nothing in this file can be reset."
          : undefined,
  );

  const fileMenu = $derived.by(() => {
    const menu: RowMenuItem[] = [];
    if (view !== "raw") {
      menu.push({
        label: "Edit as text",
        unavailable: scope === "effective" ? "Choose one file first. This view is all of them together." : undefined,
        onselect: () => router.replaceQuery({ ...arrived(), view: "raw" }),
      });
    }
    if (!comparing) menu.push({ label: "Compare files", onselect: () => router.replaceQuery({ ...arrived(), view: "compare" }) });
    if (listing) {
      menu.push({
        label: "Reset this file…",
        danger: true,
        unavailable: noReset,
        onselect: () => {
          const file = ownWords(scope as "user", project?.name ?? null);
          batch(resetEdits(items), `Reset ${file}`, "Reset file", "Reset this file and lower protection?", `Removes every recognised setting from ${file}.`);
        },
      });
    }
    return menu;
  });

  // "Back to the list" goes when it is used: the focus goes to the menu beside it.
  let tools = $state<HTMLElement>();
  let wasListing = true;
  $effect(() => {
    const now = listing;
    if (now && !wasListing) {
      void tick().then(() => {
        if (!document.activeElement || document.activeElement === document.body) tools?.querySelector<HTMLElement>("[data-row-menu]")?.focus();
      });
    }
    wasListing = now;
  });

  const levelNote = $derived.by((): string | false | undefined => {
    // The order in which files win is in each row's details.
    // Left out, the sentence says it in the words that every page uses.
    if (scope === "effective") return undefined;
    if (scope === "managed") return managedFiles.length > 0 ? undefined : "Read only. Your organisation has set nothing on this computer.";
    // The text view says it beside the text.
    if (view === "form" && layer && !layer.writable && !layer.parseProblem) return `Read only. ${layer.readOnlyReason ?? "This file cannot be changed here."}`;
    return false;
  });
  const notThereYet = $derived(listing && editable && layer && !layer.exists ? layer.file.path : null);
</script>

{#snippet categoryMenu(category: string)}
  <!-- The whole group, whatever the filters show of it. -->
  {const all = $derived(items.filter((item) => item.category === category))}
  {#if editable && category !== "Unrecognised keys" && resetEdits(all).length > 0}
    {const title = $derived(categoryTitle(category))}
    <RowMenu
      label={`More for ${title}`}
      items={[
        {
          label: `Reset ${title}…`,
          danger: true,
          onselect: () =>
            batch(
              resetEdits(all),
              `Reset "${title}" settings`,
              "Reset",
              `Reset ${title} and lower protection?`,
              `Removes every setting under ${title} from ${ownWords(scope as "user", project?.name ?? null)}.`,
            ),
        },
      ]}
    />
  {/if}
{/snippet}

{#snippet rows(members: readonly SettingItem[])}
  {const said = $derived(organisationNote(members) !== undefined)}
  {#each members as item (`${layer?.file.path ?? scope}:${item.key}`)}
    <SettingRow
      {item}
      {scope}
      file={layer?.file}
      {editable}
      project={project?.name ?? null}
      organisationSaid={said}
      suggestions={item.key === "env" ? variables : item.key === "outputStyle" ? styles.found : undefined}
      highlighted={item.key === focusKey}
      onchange={change}
    />
  {/each}
{/snippet}

<Page title="Claude settings">
  {#snippet level()}
    {#if comparing}
      <!-- Every file is on screen, so there is no level to choose. The computer is in the title bar. -->
      <p class="text-fg-muted">All your settings files side by side.</p>
    {:else}
      <LevelSentence
        value={scope}
        note={levelNote}
        onchange={(next) => router.replaceQuery({ ...arrived(), scope: next === "user" ? undefined : next, view: next === "effective" ? undefined : query.view })}
      />
    {/if}
    {#if !comparing && scope === "managed" && managedFiles.length > 1}
      <div class="text-fg-muted mt-2 text-xs">
        Read in this order, later files winning:
        {#each managedFiles as item (item.file.path)}<code class="block wrap-anywhere">{item.file.path}</code>{/each}
      </div>
    {/if}
    {#if notThereYet}
      <p class="text-fg-muted mt-3 text-xs"><code class="wrap-anywhere">{notThereYet}</code> does not exist yet. It is created the first time you change a setting here.</p>
    {/if}
  {/snippet}
  {#snippet toolbar()}
    <div class="flex w-full flex-wrap items-center gap-3" bind:this={tools}>
      {#if listing}
        <div class="relative min-w-48 flex-1">
          <Search class="text-fg-subtle size-icon pointer-events-none absolute top-1/2 left-3 -translate-y-1/2" aria-hidden="true" />
          <!-- `data-applied` is the filter the list shows now, which follows the typing after a pause. -->
          <!-- The browser's own clearing cross is in a colour of its own, so it gives way to a button. -->
          <Input
            bind:ref={searchBox}
            type="search"
            bind:value={typed}
            oninput={letGo}
            placeholder="Search settings"
            aria-label="Filter settings"
            class="w-full pr-9 pl-9.5 [&::-webkit-search-cancel-button]:hidden"
            data-applied={search}
          />
          {#if typed}
            <Button variant="ghost" size="icon-sm" class="text-fg-muted absolute top-1/2 right-1 -translate-y-1/2" aria-label="Clear the search" onclick={clearSearch}><X /></Button>
          {/if}
        </div>
        <label class="text-fg-muted flex items-center gap-2 pl-2 whitespace-nowrap">
          Only what is set
          <Switch
            checked={onlySet}
            onCheckedChange={(checked) => {
              onlySet = checked;
              letGo();
            }}
          />
        </label>
      {:else}
        <Button variant="outline" onclick={() => router.replaceQuery({ view: undefined })}><ArrowLeft aria-hidden="true" /> Back to the list</Button>
        <div class="flex-1"></div>
      {/if}
      <RowMenu label="More for this file" items={fileMenu} boxed />
    </div>
  {/snippet}

  {#if overview.isPending || (!known && registry.isPending)}
    <!-- The room of a section's title, so that the card does not move when the rows arrive. -->
    <div class="flex flex-col gap-3">
      <div class="px-row-x text-lg" aria-hidden="true"><span class="bg-hover inline-block w-44 animate-pulse rounded-xs">&nbsp;</span></div>
      <LoadingRows rows={6} label="Loading settings" />
    </div>
  {:else if overview.error}
    <ReadError title="The settings could not be read" error={overview.error} onretry={() => overview.refetch()} />
  {:else if !known && registry.error}
    <ReadError title="The settings could not be read" error={registry.error} onretry={() => registry.refetch()} />
  {:else}
    {#if registry.error}
      <!-- Nothing is blocked: the list the app ships with and the files are shown. -->
      <div class="px-row-x flex flex-wrap items-start gap-3">
        <div class="min-w-0 flex-1 basis-80">
          <Chip tone="warning">The installed version could not be read</Chip>
          <p class="text-fg-muted pl-3.75 text-xs wrap-anywhere">{registry.error.message} What is shown comes from the list this app ships with and from your files.</p>
        </div>
        <Button
          variant="outline"
          size="sm"
          class="aria-disabled:pointer-events-none aria-disabled:opacity-50 ml-auto"
          aria-disabled={registry.isFetching}
          onclick={() => !registry.isFetching && registry.refetch()}>Try again</Button
        >
      </div>
    {/if}
    <BrokenFile files={unread} {unknown} link={view !== "raw"} />
    {#if globalUnread && !comparing && view === "form"}
      <Notice tone="danger" title="Claude Code's own settings file could not be read">
        Some settings are kept in <code>~/.claude.json</code>, so what it holds is not known. It also holds sign-in data, so the app does not open it: correct it
        in a text editor.
      </Notice>
    {/if}
    {#if comparing && overview.data}
      <CompareScopes overview={overview.data} entries={known?.entries ?? []} project={project?.name ?? null} />
    {:else}
      {#if view === "raw" && layer}
        <Section title="Edit as text" plain>
          {#if !showRaw}
            <Notice tone="warning" title={unreadable ? "This file may hold credentials" : "This file holds credentials"}>
              {#if unreadable}
                The file is not valid JSON, so the app cannot tell whether it holds credentials.
              {:else}
                {credentialSummary(secretKeys)}
              {/if}
              This view shows the file exactly as it is written, so {unreadable ? "any" : "they"} would be on screen. Check that no one else can see your screen first{unreadable
                ? "."
                : ", or use the list, which keeps them hidden."}
              {#snippet actions()}
                <Button variant="outline" size="sm" onclick={() => (revealed = layerKey)}>Show the file, including credentials</Button>
              {/snippet}
            </Notice>
          {:else}
            {#each files as item (item.file.path)}
              {#if files.length > 1}<h3 class="text-fg px-row-x text-sm wrap-anywhere">{item.file.path}</h3>{/if}
              <RawFileEditor
                file={item.file}
                readOnlySaid={scope === "managed"}
                revealed={layerKey !== null && revealed === layerKey}
                feature="settings"
                summary={`Edited ${ownWords(item.scope, project?.name ?? null)} as text`}
                template={"{\n  \n}\n"}
                onsave={() => (savedHere = layerKey)}
              />
            {/each}
          {/if}
        </Section>
      {:else if unknown}
        <!-- What is said above stands in for the list. -->
      {:else if groups.length === 0 && globals.length === 0}
        <Card>
          <EmptyState
            title={search ? "No settings match" : unread.length > 0 || globalUnread ? "Nothing is set in the files that can be read" : "Nothing is set here"}
            description={search ? "Try another word, or the name of the setting." : "Turn off \"Only what is set\" to see every available setting."}
          >
            {#snippet actions()}
              {#if filtering}<Button variant="outline" onclick={showAll}>Show all settings</Button>{/if}
            {/snippet}
          </EmptyState>
        </Card>
      {:else}
        {#if outdated.length > 0}
          <Section>
            <Row title={outdated.length === 1 ? "A setting in this file is outdated" : "Some settings in this file are outdated"} description={`${outdated.map((item) => item.why).join(". ")}.`}>
              {#snippet control()}
                <Button variant="outline" onclick={() =>
                    batch(
                      outdated.flatMap((item) => item.edits),
                      "Updated outdated settings",
                      "Update file",
                    )}>Review the update…</Button
                >
              {/snippet}
            </Row>
          </Section>
        {/if}
        {#each shown.open as [category, members] (category)}
          <Section title={categoryTitle(category)} count={filtering ? members.length : undefined} description={organisationNote(members)} class="group/category">
            {#snippet aside()}
              <!-- Seldom used: it shows while the group is pointed at or holds the focus. -->
              <div class="-my-1 opacity-0 group-focus-within/category:opacity-100 group-hover/category:opacity-100 has-data-[state=open]:opacity-100">{@render categoryMenu(category)}</div>
            {/snippet}
            {@render rows(members)}
          </Section>
        {/each}
        {#if filtering && globals.length > 0 && overview.data}
          <Section title={GLOBAL_TITLE} count={globals.length} description={GLOBAL_ABOUT}>
            <GlobalSettings rows={globals} values={overview.data.globalValues} {focusKey} />
          </Section>
        {/if}
        {#if !filtering && (shown.folded.length > 0 || globals.length > 0)}
          <Section title="More categories">
            {#each shown.folded as [category, members] (category)}
              <CategoryFold
                title={categoryTitle(category)}
                note={organisationNote(members)}
                count={members.length}
                changed={scope === "effective" ? undefined : members.filter(isSet).length}
                open={isOpen(category)}
                ontoggle={() => toggle(category)}
              >
                {#snippet menu()}{@render categoryMenu(category)}{/snippet}
                {@render rows(members)}
              </CategoryFold>
            {/each}
            {#if globals.length > 0 && overview.data}
              {const values = $derived(overview.data.globalValues)}
              <CategoryFold title={GLOBAL_TITLE} note={GLOBAL_ABOUT} count={globals.length} open={isOpen(GLOBAL_TITLE)} ontoggle={() => toggle(GLOBAL_TITLE)}>
                <GlobalSettings rows={globals} {values} {focusKey} />
              </CategoryFold>
            {/if}
          </Section>
        {/if}
        {#if hiddenAdvanced > 0}
          <p class="text-fg-muted px-row-x">
            {hiddenAdvanced} advanced {hiddenAdvanced === 1 ? "setting is" : "settings are"} hidden.
            <button type="button" class="text-fg min-h-6 font-medium underline underline-offset-2" onclick={() => session.setAdvanced(true)}>Show them</button>
          </p>
        {/if}
      {/if}
    {/if}
  {/if}
</Page>
