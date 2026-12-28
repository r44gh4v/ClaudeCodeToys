<script lang="ts">
  import { onMount } from "svelte";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plus from "@lucide/svelte/icons/plus";
  import ShieldAlert from "@lucide/svelte/icons/shield-alert";
  import X from "@lucide/svelte/icons/x";
  import ScopePicker, { scopeFromQuery } from "@/components/ScopePicker.svelte";
  import { Button, Chip, EmptyState, ErrorState, Input, LoadingRows, Notice, Page, Section, Segmented, scopeMeta } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { ConfigScope, JsonValue, RuleList, RuleReport } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useEnvironments, useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import SettingRow from "@/components/settings/SettingRow.svelte";
  import { type SettingItem, buildItems, layerFor } from "@/components/settings/model";
  import ChangeRuleDialog from "./ChangeRuleDialog.svelte";
  import { type RuleTarget, lists, removeEdit, rulesByPlace, rulesIn } from "./rules";

  const projects = useProjects();
  const environments = useEnvironments();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const env = $derived(environments.data?.find((item) => item.id === session.environment));

  const overview = useCommand(
    "settings_overview",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending },
  );
  // Whether a sandbox that is on can run at all. Programs are looked for, never run.
  const sandboxProblems = useCommand(
    "sandbox_check",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending },
  );
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting"] }), { staleTime: 5 * 60_000 });

  const scope = $derived(scopeFromQuery(router.location.query.scope, project !== undefined, ["user", "project", "local", "managed", "effective"]));
  const layer = $derived(overview.data ? layerFor(overview.data, scope) : undefined);
  const editable = $derived(scope !== "effective" && scope !== "managed" && (layer?.writable ?? false) && !layer?.parseProblem);

  interface ShownRule {
    rule: string;
    list: RuleList;
    /** Scopes that contain the rule (several in the combined view). */
    scopes: ConfigScope[];
    /** It holds a credential. */
    hidden: boolean;
    /** Its place in the file, in the view of one level. */
    index?: number;
  }

  const shown = $derived.by((): ShownRule[] => {
    if (!overview.data) return [];
    const result: ShownRule[] = [];
    const layers = scope === "effective" ? overview.data.layers.filter((item) => item.exists && !item.parseProblem) : overview.data.layers.filter((item) => item.scope === scope);
    for (const { list } of lists) {
      for (const item of layers) {
        for (const { rule, index } of rulesIn(item.value, list)) {
          const hidden = item.secretKeys.includes(`permissions.${list}[${index}]`);
          // One level shows every entry, also one written twice; the combined view names each rule once.
          const existing = scope === "effective" ? result.find((entry) => entry.rule === rule && entry.list === list) : undefined;
          if (existing) {
            if (!existing.scopes.includes(item.scope)) existing.scopes.push(item.scope);
          } else {
            result.push({ rule, list, scopes: [item.scope], hidden, ...(scope === "effective" ? {} : { index }) });
          }
        }
      }
    }
    return result;
  });

  // A rule holding a credential stays hidden until asked for, in the file or
  // the project's combined view where it was asked for.
  let revealedRules = $state<string[]>([]);
  const place = $derived(layer ? `${layer.file.environment}:${layer.file.path}` : `${session.environment}:${session.projectId}:effective`);

  const reports = useCommand("permissions_explain", () => ({ rules: shown.map(({ rule, list }) => ({ rule, list })) }), {
    enabled: () => shown.length > 0,
    staleTime: Infinity,
  });
  function reportFor(entry: ShownRule): RuleReport | undefined {
    const index = shown.indexOf(entry);
    const report = reports.data?.[index];
    return report && report.analysis.rule === entry.rule.trim() ? report : undefined;
  }

  // Adding a rule: explained as it is typed.
  // What is typed belongs to the file it was typed for.
  let typed = $state({ path: "", text: "" });
  const draftRule = $derived(typed.path === (layer?.file.path ?? "") ? typed.text : "");
  const setRule = (text: string) => (typed = { path: layer?.file.path ?? "", text });
  onMount(() => drafts.guard({ dirty: () => draftRule.trim() !== "", label: () => "the rule you were adding", discard: () => setRule("") }));
  let draftList = $state<RuleList>("allow");
  let explainedDraft = $state("");
  $effect(() => {
    const current = draftRule.trim();
    const timer = setTimeout(() => (explainedDraft = current), 200);
    return () => clearTimeout(timer);
  });
  const draftReport = useCommand("permissions_explain", () => ({ rules: [{ rule: explainedDraft, list: draftList }] }), {
    enabled: () => explainedDraft !== "",
    staleTime: Infinity,
  });
  const preview = $derived(explainedDraft !== "" && explainedDraft === draftRule.trim() ? draftReport.data?.[0] : undefined);

  async function add() {
    const rule = draftRule.trim();
    if (!layer || !rule) return;
    const saved = await changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [{ op: "arrayAdd", path: ["permissions", draftList], value: rule }] } },
      { feature: "permissions", summary: `Added the ${draftList} rule ${rule}` },
    );
    if (saved) setRule("");
  }

  // The rule being changed, held as it was when it was chosen.
  let changing = $state.raw<RuleTarget | null>(null);
  // It belongs to the file it was chosen in.
  const target = $derived(changing && changing.file.path === layer?.file.path && changing.file.environment === layer.file.environment ? changing : null);

  function choose(entry: ShownRule, masked: boolean) {
    if (!layer || entry.index === undefined) return;
    changing = {
      file: layer.file,
      revision: layer.revision ?? null,
      list: entry.list,
      index: entry.index,
      rule: entry.rule,
      secret: entry.hidden,
      masked,
      rules: rulesByPlace(layer.value),
    };
  }

  async function remove(entry: ShownRule) {
    if (!layer || entry.index === undefined) return;
    await changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [removeEdit(layer.value, entry.list, entry.index, entry.rule)] } },
      // The summary is shown on screen, so it never names a rule that was hidden.
      { feature: "permissions", summary: entry.hidden ? `Removed ${entry.list === "deny" ? "a" : "an"} ${entry.list} rule that holds a credential` : `Removed the ${entry.list} rule ${entry.rule}` },
    );
  }

  const items = $derived(overview.data && registry.data ? buildItems(registry.data.entries, overview.data, scope) : []);
  const ruleKeys = ["permissions.allow", "permissions.ask", "permissions.deny"];
  const modeItems = $derived(items.filter((item) => item.key.startsWith("permissions.") && !ruleKeys.includes(item.key) && (session.advanced || !(item.entry?.advanced ?? true) || item.here !== undefined)));
  const sandboxItems = $derived(
    items.filter((item) => item.key.startsWith("sandbox.") && (session.advanced || item.key === "sandbox.enabled" || item.here !== undefined || item.effective !== undefined)),
  );
  const sandboxUnsupported = $derived(env?.os === "windows");

  async function change(item: SettingItem, value: JsonValue | undefined) {
    if (!layer) return false;
    return changes.apply(
      {
        file: layer.file,
        baseRevision: layer.revision ?? null,
        change: { kind: "jsonEdits", edits: [value === undefined ? { op: "remove", path: item.path } : { op: "set", path: item.path, value }] },
      },
      { feature: "permissions", summary: `Changed "${item.title}"` },
    );
  }

  const listOptions = [
    { value: "allow" as const, label: "Allow" },
    { value: "ask" as const, label: "Ask" },
    { value: "deny" as const, label: "Block" },
  ];
</script>

<Page
  title="Permissions"
  description="What Claude may do without asking, what it must always ask about, and what is off limits. Changes that loosen protection are shown for confirmation first."
>
  {#snippet toolbar()}
    <ScopePicker value={scope} hasProject={project !== undefined} />
  {/snippet}

  {#if overview.isPending || registry.isPending}
    <LoadingRows rows={5} label="Loading permissions" />
  {:else if overview.error}
    <ErrorState message={overview.error.message} detail={overview.error.detail} onretry={() => overview.refetch()} />
  {:else if registry.error}
    <ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} />
  {:else}
    {#if scope === "effective"}
      <Notice tone="info" title="This is the combined result">Rules from every level are joined together. A block always wins, then always-ask, then allow. Choose a level above to make changes.</Notice>
    {:else if scope === "managed"}
      <Notice tone="info" title="Managed rules are read-only">{layer?.exists ? "These are set by your organisation." : "No managed settings are installed on this computer."}</Notice>
    {:else if layer?.parseProblem}
      <Notice tone="danger" title="This settings file is not valid JSON">Fix it on the Claude settings page (JSON view) before changing permissions here.</Notice>
    {:else if layer && !layer.writable}
      <Notice tone="info" title="Read-only">{layer.readOnlyReason ?? "This file cannot be changed here."}</Notice>
    {/if}

    {#if editable}
      <section class="bg-surface rounded-surface shadow-raised flex flex-col gap-3 border-[length:var(--border-w)] p-4">
        <h2 class="text-fg text-lg">Add a rule</h2>
        <form
          class="flex flex-wrap items-center gap-2"
          onsubmit={(event) => {
            event.preventDefault();
            void add();
          }}
        >
          <Segmented label="What the rule does" value={draftList} options={listOptions} onchange={(list) => (draftList = list)} />
          <Input bind:value={() => draftRule, setRule} placeholder="Bash(npm run test *)" aria-label="Rule" spellcheck={false} autocomplete="off" class="min-w-64 flex-1 font-mono text-xs" />
          <Button type="submit" disabled={!draftRule.trim() || changes.busy || preview?.analysis.valid === false}><Plus /> Add rule</Button>
        </form>
        {#if preview}
          <div
            class={cn("rounded-control flex items-start gap-2 px-3 py-2", !preview.analysis.valid ? "bg-danger-subtle" : preview.analysis.riskyToAllow && draftList === "allow" ? "bg-warning-subtle" : "bg-sunken")}
            aria-live="polite"
          >
            <div class="min-w-0 flex-1">
              <p class="text-fg">{preview.explanation}</p>
              {#each preview.analysis.notes as note (note)}<p class="text-fg-muted mt-1 text-xs">{note}</p>{/each}
              {#if preview.analysis.valid && preview.analysis.riskyToAllow && draftList === "allow"}
                <p class="text-warning-fg mt-1 text-xs font-medium">This is broad enough to delete files or send data elsewhere. You will be asked to confirm.</p>
              {/if}
            </div>
          </div>
        {:else}
          <p class="text-fg-muted text-xs">
            Write a tool name, optionally with what it applies to in brackets: <code>Read(./.env)</code>, <code>Bash(git status)</code>,
            <code>WebFetch(domain:example.com)</code>. A <code>*</code> matches anything.
          </p>
        {/if}
      </section>
    {/if}

    {#each lists as group (group.list)}
      {const members = $derived(shown.filter((entry) => entry.list === group.list))}
      <Section title={group.title} description={group.description}>
        {#snippet aside()}<span class="text-fg-subtle text-xs tabular-nums">{members.length}</span>{/snippet}
        {#if members.length === 0}
          <p class="text-fg-subtle px-4 py-3">{scope === "effective" ? group.empty.replace(" at this level", "") : group.empty}</p>
        {/if}
        {#each members as entry (`${entry.index ?? ""}:${entry.rule}`)}
          {const id = $derived(`${place}:${entry.list}:${entry.rule}`)}
          {const hidden = $derived(entry.hidden && !revealedRules.includes(id))}
          {const report = $derived(hidden ? undefined : reportFor(entry))}
          <div class="flex items-start gap-3 px-4 py-2.5">
            <div class="min-w-0 flex-1">
              <code class="text-fg text-xs break-all">{hidden ? "••••••••" : entry.rule}</code>
              {#if hidden}
                <Button variant="outline" size="sm" class="ml-2" aria-label="Show the rule, including the credential" onclick={() => (revealedRules = [...revealedRules, id])}>Show</Button>
              {/if}
              {#if report}
                <p class="text-fg-muted mt-0.5">{report.explanation}</p>
                {#each report.analysis.notes as note (note)}<p class="text-fg-subtle mt-0.5 text-xs">{note}</p>{/each}
              {/if}
              <div class="mt-1 flex flex-wrap items-center gap-1.5">
                {#if report && !report.analysis.valid}<Chip tone="danger">Not valid: Claude Code skips it</Chip>{/if}
                {#if report?.analysis.valid && report.analysis.riskyToAllow && entry.list === "allow"}
                  <Chip tone="warning"><ShieldAlert class="size-3" /> Very broad</Chip>
                {/if}
                {#if scope === "effective"}
                  {#each entry.scopes as from (from)}<Chip class={scopeMeta[from].text}>{scopeMeta[from].label}</Chip>{/each}
                {/if}
              </div>
            </div>
            {#if editable}
              <Button variant="ghost" size="icon-sm" aria-label={hidden ? "Change the hidden rule" : `Change the rule ${entry.rule}`} disabled={changes.busy} onclick={() => choose(entry, hidden)}><Pencil /></Button>
              <Button variant="ghost" size="icon-sm" aria-label={hidden ? "Remove the hidden rule" : `Remove the rule ${entry.rule}`} disabled={changes.busy} onclick={() => remove(entry)}><X /></Button>
            {/if}
          </div>
        {/each}
      </Section>
    {/each}

    {#if modeItems.length > 0}
      <Section title="How sessions start" description="The permission mode a new session begins in, and related switches.">
        {#each modeItems as item (`${layer?.file.path ?? scope}:${item.key}`)}
          <SettingRow {item} {scope} file={layer?.file} {editable} onchange={change} />
        {/each}
      </Section>
    {/if}

    <Section title="Sandbox" description="A fence around the commands Claude runs, so that a mistake does less damage. By default it limits where they can write, not what they can read, and they can still run outside it: on a second try, or when the sandbox cannot start.">
      {#if sandboxUnsupported}
        <div class="p-4">
          <Notice tone="warning" title="Not available on Windows">
            Claude Code's sandbox works on macOS, Linux and WSL 2. On Windows itself these settings have no effect. To use it, run Claude Code inside WSL and switch to
            that environment at the top of the window.
          </Notice>
        </div>
      {/if}
      {#each sandboxProblems.data ?? [] as problem (problem.id)}
        <div class="p-4">
          <Notice tone="warning" title={problem.title}>{problem.detail}</Notice>
        </div>
      {/each}
      {#if sandboxProblems.error}
        <div class="p-4">
          <Notice tone="warning" failed title="The sandbox was not checked">Whether it can run here could not be found out. {sandboxProblems.error.message}</Notice>
        </div>
      {/if}
      {#if sandboxItems.length === 0}
        <EmptyState title="No sandbox settings found" description="Your version of Claude Code does not report any." />
      {/if}
      {#each sandboxItems as item (`${layer?.file.path ?? scope}:${item.key}`)}
        <SettingRow {item} {scope} file={layer?.file} {editable} onchange={change} />
      {/each}
    </Section>
  {/if}
</Page>

{#if target}
  <ChangeRuleDialog {target} revision={layer?.revision ?? null} onclose={() => (changing = null)} />
{/if}
