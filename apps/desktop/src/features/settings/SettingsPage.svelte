<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import RawFileEditor from "@/components/RawFileEditor.svelte";
  import { Button, EmptyState, ErrorState, Input, LoadingRows, Notice, Page, Section, Segmented, Switch, scopeMeta } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { JsonEdit, JsonValue } from "@/lib/ipc";
  import { lessMotion } from "@/lib/motion";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { useEnvironmentStatus, useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import SettingRow from "@/components/settings/SettingRow.svelte";
  import {
    type ScopeView,
    type SettingItem,
    buildItems,
    compareCategories,
    credentialSummary,
    globalRows,
    layerFor,
    matchesSearch,
    outdatedSettings,
    resetEdits,
  } from "@/components/settings/model";
  import CompareScopes from "./CompareScopes.svelte";
  import GlobalSettings from "./GlobalSettings.svelte";

  const projects = useProjects();
  const status = useEnvironmentStatus();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));

  const overview = useCommand(
    "settings_overview",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending },
  );
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting", "env-var"] }), { staleTime: 5 * 60_000 });
  // The first look at an installation can take most of a minute in WSL, and
  // adds no setting, so the page does not wait for it.
  const bundled = useCommand("registry_bundled", () => ({ environment: session.environment, kinds: ["setting", "env-var"] }), {
    enabled: () => registry.data === undefined,
  });
  const known = $derived(registry.data ?? bundled.data);
  const variables = $derived((known?.entries ?? []).filter((entry) => entry.kind === "env-var").map((entry) => ({ name: entry.name, description: entry.description })));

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

  const scopeOptions = $derived([
    { value: "user" as const, label: "User", title: scopeMeta.user.affects },
    { value: "project" as const, label: "Project", title: project ? scopeMeta.project.affects : "Choose a project first", disabled: !project },
    { value: "local" as const, label: "Local", title: project ? scopeMeta.local.affects : "Choose a project first", disabled: !project },
    { value: "managed" as const, label: "Managed", title: scopeMeta.managed.affects },
    { value: "effective" as const, label: "In effect", title: "What Claude Code ends up using, and where each value comes from" },
  ]);

  // Organisation settings can be several files, merged in order.
  const managedFiles = $derived(overview.data?.layers.filter((item) => item.scope === "managed" && item.exists) ?? []);
  const layer = $derived(overview.data ? layerFor(overview.data, scope) : undefined);
  const editable = $derived(scope !== "effective" && scope !== "managed" && (layer?.writable ?? false) && !layer?.parseProblem);

  // The JSON view shows the file as written and cannot mask it, so a file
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

  const visible = $derived(
    items.filter((item) => {
      if (item.key === focusKey) return true;
      if (!matchesSearch(item, search)) return false;
      const isSet = scope === "effective" ? item.effective !== undefined : item.here !== undefined;
      if (onlySet) return isSet;
      // Advanced settings stay out of the way unless asked for, searched for or already set.
      return session.advanced || search.trim() !== "" || isSet || !(item.entry?.advanced ?? true);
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
    return [...byCategory.entries()].sort(([a], [b]) => compareCategories(a, b));
  });

  const globals = $derived(
    (scope === "user" || scope === "effective") && overview.data
      ? globalRows(known?.entries ?? [], overview.data.globalValues, { search, onlySet, focusKey })
      : [],
  );

  const hiddenAdvanced = $derived(session.advanced ? 0 : items.length - visible.length);

  async function change(item: SettingItem, value: JsonValue | undefined) {
    if (!layer) return false;
    const edit: JsonEdit = value === undefined ? { op: "remove", path: item.path } : { op: "set", path: item.path, value };
    return changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [edit] } },
      {
        feature: "settings",
        summary: value === undefined ? `Removed "${item.title}" from ${scopeMeta[layer.scope].label.toLowerCase()} settings` : `Changed "${item.title}"`,
      },
    );
  }

  const outdated = $derived(editable && overview.data ? outdatedSettings(items, overview.data, scope, status.data?.activeVersion ?? null) : []);

  /** Several removals or moves in one file, shown together and saved as one change. */
  function batch(edits: JsonEdit[], summary: string, confirmLabel: string) {
    if (!layer || edits.length === 0) return;
    void changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits } },
      { feature: "settings", summary, review: true, confirmLabel },
    );
  }

  function categoryId(category: string): string {
    return `category-${category.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
  }

  function jump(category: string) {
    document.getElementById(categoryId(category))?.scrollIntoView({ block: "start", behavior: lessMotion() ? "auto" : "smooth" });
  }
</script>

<Page title="Claude settings" description="Every setting Claude Code reads, with the file each value comes from. Changes are saved straight away and can be undone." wide>
  {#snippet toolbar()}
    <Segmented
      label="Which settings file"
      value={scope}
      options={scopeOptions}
      onchange={(next) => router.replaceQuery({ scope: next === "user" ? undefined : next, view: next === "effective" || comparing ? undefined : query.view })}
    />
    <Button variant="outline" size="sm" aria-pressed={comparing} onclick={() => router.replaceQuery({ view: comparing ? undefined : "compare" })}>Compare files</Button>
    {#if editable && view === "form" && !comparing && resetEdits(items).length > 0}
      <Button
        variant="outline"
        size="sm"
        onclick={() => batch(resetEdits(items), `Reset the ${scopeMeta[scope as "user"].label.toLowerCase()} settings`, "Reset file")}>Reset this file…</Button
      >
    {/if}
    {#if scope !== "effective" && !comparing}
      <Segmented
        label="Editor"
        value={view}
        options={[
          { value: "form", label: "Form" },
          { value: "raw", label: "JSON" },
        ]}
        onchange={(next) => router.replaceQuery({ view: next === "raw" ? "raw" : undefined })}
      />
    {/if}
    <div class="flex-1"></div>
    {#if view === "form" && !comparing}
      <label class="text-fg-muted flex items-center gap-2">
        <Switch size="sm" checked={onlySet} onCheckedChange={(checked) => (onlySet = checked)} />
        Only what is set
      </label>
      <div class="relative">
        <Search class="text-fg-subtle pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2" />
        <Input type="search" bind:value={typed} placeholder="Filter settings" aria-label="Filter settings" class="w-56 pl-8" />
      </div>
    {/if}
  {/snippet}

  {#if overview.isPending || (!known && registry.isPending)}
    <LoadingRows rows={6} label="Loading settings" />
  {:else if overview.error}
    <ErrorState message={overview.error.message} detail={overview.error.detail} onretry={() => overview.refetch()} />
  {:else if !known && registry.error}
    <ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} />
  {:else}
    {#if registry.error}
      <Notice tone="warning" title="The installed version could not be read">
        <p>{registry.error.message} What is shown comes from the list this app ships with and from your files.</p>
        <Button variant="outline" size="sm" class="mt-2" disabled={registry.isFetching} onclick={() => registry.refetch()}>Try again</Button>
      </Notice>
    {/if}
    {#if comparing && overview.data}
      <CompareScopes overview={overview.data} entries={known?.entries ?? []} />
    {:else}
    {#if scope === "effective"}
      <Notice tone="info" title="This is the combined result">
        Claude Code merges every file: managed wins over local, local over project, project over user. Lists are joined. Choose a file above to change a value.
      </Notice>
    {:else if scope === "managed"}
      <Notice tone="info" title="Managed settings are read-only">
        {managedFiles.length > 0 ? "These are set by your organisation and override everything else." : "No managed settings are installed on this computer."}
        {#if managedFiles.length > 1}
          Read in this order, later files winning:
          {#each managedFiles as item (item.file.path)}<code class="block text-xs break-all">{item.file.path}</code>{/each}
        {/if}
      </Notice>
    {:else if layer?.parseProblem}
      <Notice tone="danger" title="This file is not valid JSON, so the form is read-only">
        Line {layer.parseProblem.line}: {layer.parseProblem.message}. Claude Code ignores the file until it is fixed.
        {#snippet actions()}
          <button type="button" class="text-fg font-medium underline underline-offset-2" onclick={() => router.replaceQuery({ view: "raw" })}>Fix it as JSON</button>
        {/snippet}
      </Notice>
    {:else if layer && !layer.writable && view === "form"}
      <Notice tone="info" title="Read-only">{layer.readOnlyReason ?? "This file cannot be changed here."}</Notice>
    {:else if layer && !layer.exists}
      <Notice tone="info">
        <code class="text-xs break-all">{layer.file.path}</code> does not exist yet. It is created the first time you change a setting here.
      </Notice>
    {/if}

    {#if view === "raw" && layer && !showRaw}
      <Notice tone="warning" title={unreadable ? "This file may hold credentials" : "This file holds credentials"}>
        {#if unreadable}
          The file is not valid JSON, so the app cannot tell whether it holds credentials.
        {:else}
          {credentialSummary(secretKeys)}
        {/if}
        The JSON view shows the file exactly as it is written, so {unreadable ? "any" : "they"} would be on screen. Check that no one else can see your screen first{unreadable
          ? "."
          : ", or use the form, which keeps them hidden."}
        {#snippet actions()}
          <Button variant="outline" size="sm" onclick={() => (revealed = layerKey)}>Show the file, including credentials</Button>
        {/snippet}
      </Notice>
    {:else if view === "raw" && layer}
      {#each files as item (item.file.path)}
        {#if files.length > 1}<h2 class="text-fg text-sm break-all">{item.file.path}</h2>{/if}
        <RawFileEditor file={item.file} revealed={layerKey !== null && revealed === layerKey} feature="settings" summary={`Edited ${scopeMeta[item.scope].label.toLowerCase()} settings as JSON`} template={"{\n  \n}\n"} onsave={() => (savedHere = layerKey)} />
      {/each}
    {:else if groups.length === 0 && globals.length === 0}
      <EmptyState
        title={search ? "No settings match" : "Nothing is set here"}
        description={search ? "Try the key name, such as defaultMode, or part of the description." : "Turn off \"Only what is set\" to see every available setting."}
      />
    {:else}
      {#if outdated.length > 0}
        <Notice tone="warning" title={outdated.length === 1 ? "A setting in this file is outdated" : "Some settings in this file are outdated"}>
          {outdated.map((item) => item.why).join(". ")}.
          {#snippet actions()}
            <Button variant="outline" size="sm" onclick={() =>
                batch(
                  outdated.flatMap((item) => item.edits),
                  "Updated outdated settings",
                  "Update file",
                )}>Review the update…</Button
            >
          {/snippet}
        </Notice>
      {/if}
      <!-- In a narrow window the categories sit above the settings, side by side. -->
      <div class="flex flex-col gap-8 md:flex-row md:items-start">
        <nav
          aria-label="Setting categories"
          class="flex w-full shrink-0 flex-wrap gap-px md:sticky md:top-0 md:max-h-[calc(100dvh-20rem)] md:w-48 md:flex-col md:flex-nowrap md:overflow-y-auto"
        >
          {#each groups as [category, members] (category)}
            <button
              type="button"
              onclick={() => jump(category)}
              class="text-fg-muted hover:bg-hover hover:text-fg rounded-control flex items-center gap-2 px-2.5 py-1.5 text-left transition-colors"
            >
              <span class="min-w-0 flex-1 truncate">{category}</span>
              <span class="text-fg-subtle text-xs tabular-nums">{members.length}</span>
            </button>
          {/each}
        </nav>
        <div class="flex w-full min-w-0 flex-col gap-8 md:flex-1">
          {#each groups as [category, members] (category)}
            <div id={categoryId(category)} class="scroll-mt-4">
              <Section title={category}>
                {#snippet aside()}
                  <!-- The whole group, whatever the filters show of it. -->
                  {const all = $derived(items.filter((item) => item.category === category))}
                  {#if editable && resetEdits(all).length > 0 && category !== "Unrecognised keys"}
                    <Button variant="ghost" size="sm" aria-label={`Reset ${category}`} onclick={() => batch(resetEdits(all), `Reset "${category}" settings`, "Reset")}>Reset…</Button>
                  {/if}
                {/snippet}
                {#each members as item (`${layer?.file.path ?? scope}:${item.key}`)}
                  <SettingRow {item} {scope} file={layer?.file} {editable} suggestions={item.key === "env" ? variables : undefined} highlighted={item.key === focusKey} onchange={change} />
                {/each}
              </Section>
            </div>
          {/each}
          {#if globals.length > 0 && overview.data}
            <GlobalSettings rows={globals} values={overview.data.globalValues} {focusKey} />
          {/if}
          {#if hiddenAdvanced > 0 && !onlySet}
            <p class={cn("text-fg-muted text-center")}>
              {hiddenAdvanced} advanced {hiddenAdvanced === 1 ? "setting is" : "settings are"} hidden.
              <button type="button" class="text-brand-fg font-medium hover:underline" onclick={() => session.setAdvanced(true)}>Show them</button>
            </p>
          {/if}
        </div>
      </div>
    {/if}
    {/if}
  {/if}
</Page>
