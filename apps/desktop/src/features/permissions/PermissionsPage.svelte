<script lang="ts">
  import { onMount, tick } from "svelte";
  import BrokenFile from "@/components/BrokenFile.svelte";
  import LevelSentence, { scopeFromQuery } from "@/components/LevelSentence.svelte";
  import { Button, Card, Chip, CodeText, ErrorState, Input, LoadingRows, Page, Row, RowMenu, type RowMenuItem, Section, Segmented } from "@/design-system";
  import type { ConfigScope, JsonValue, RuleList, RuleReport } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { useEnvironments, useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { levelMark } from "@/components/levels";
  import { type SettingItem, buildItems, layerFor } from "@/components/settings/model";
  import ChangeRuleDialog from "./ChangeRuleDialog.svelte";
  import PermissionSettingRow from "./PermissionSettingRow.svelte";
  import { type RuleTarget, aRule, changeSummary, lists, loosening, removeEdit, ruleEdits, rulesByPlace, rulesIn, theRule } from "./rules";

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
  // A file that does not parse says nothing: no list or value of its level is shown as if it did.
  const broken = $derived(scope !== "effective" && (overview.data?.layers.some((each) => each.scope === scope && each.parseProblem) ?? false));
  const editable = $derived(scope !== "effective" && scope !== "managed" && (layer?.writable ?? false) && !broken);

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
      { feature: "permissions", summary: `Added ${theRule(draftList, rule)}`, ...loosening(null, draftList) },
    );
    if (saved) setRule("");
  }

  // The rule being changed, held as it was when it was chosen.
  let changing = $state.raw<RuleTarget | null>(null);
  // It belongs to the file it was chosen in.
  const target = $derived(changing && changing.file.path === layer?.file.path && changing.file.environment === layer.file.environment ? changing : null);

  function targetOf(entry: ShownRule, masked: boolean): RuleTarget | null {
    if (!layer || entry.index === undefined) return null;
    return {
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

  async function move(entry: ShownRule, list: RuleList) {
    const found = targetOf(entry, false);
    if (!found) return;
    const moved = await changes.apply(
      { file: found.file, baseRevision: found.revision, change: { kind: "jsonEdits", edits: ruleEdits(found, list, entry.rule) } },
      { feature: "permissions", summary: changeSummary(found, list, entry.rule), ...loosening(entry.list, list) },
    );
    if (!moved) return;
    // The row went to the other list: the focus goes to its menu there.
    await tick();
    const menus = document.querySelectorAll<HTMLElement>(`[data-rules="${list}"] [data-row-menu]`);
    menus[menus.length - 1]?.focus();
  }

  async function remove(entry: ShownRule) {
    if (!layer || entry.index === undefined) return;
    const at = shown.filter((item) => item.list === entry.list).indexOf(entry);
    const removed = await changes.apply(
      { file: layer.file, baseRevision: layer.revision ?? null, change: { kind: "jsonEdits", edits: [removeEdit(layer.value, entry.list, entry.index, entry.rule)] } },
      // The summary is shown on screen, so it never names a rule that was hidden.
      { feature: "permissions", summary: entry.hidden ? `Removed ${aRule(entry.list)} that holds a credential` : `Removed ${theRule(entry.list, entry.rule)}`, ...loosening(entry.list, null) },
    );
    if (!removed) return;
    // The row went with its menu: the focus goes to the menu of the row that took its place.
    await tick();
    const menus = document.querySelectorAll<HTMLElement>(`[data-rules="${entry.list}"] [data-row-menu]`);
    menus[Math.min(at, menus.length - 1)]?.focus();
  }

  function menuItems(entry: ShownRule, masked: boolean): RowMenuItem[] {
    const inList = (list: RuleList) => rulesIn(layer?.value, list).some((item) => item.rule === entry.rule);
    return [
      { label: "Change", onselect: () => (changing = targetOf(entry, masked)) },
      ...lists
        .filter((other) => other.list !== entry.list)
        .map((other, index) => ({
          label: `Move to ${other.title}`,
          group: index === 0,
          ...(inList(other.list) ? { unavailable: "That list has this rule already." } : {}),
          onselect: () => void move(entry, other.list),
        })),
      { label: "Remove", danger: true, onselect: () => void remove(entry) },
    ];
  }

  const items = $derived(overview.data && registry.data ? buildItems(registry.data.entries, overview.data, scope) : []);
  const ruleKeys = ["permissions.allow", "permissions.ask", "permissions.deny"];
  // The mode comes first: it decides what every rule below is added to.
  const modeItems = $derived(
    items
      .filter((item) => item.key.startsWith("permissions.") && !ruleKeys.includes(item.key) && (session.advanced || !(item.entry?.advanced ?? true) || item.here !== undefined))
      .toSorted((a, b) => Number(b.key === "permissions.defaultMode") - Number(a.key === "permissions.defaultMode")),
  );
  // The switch itself stands first, as the starting mode does above.
  const sandboxItems = $derived(
    items
      .filter((item) => item.key.startsWith("sandbox.") && (session.advanced || item.key === "sandbox.enabled" || item.here !== undefined || item.effective !== undefined))
      .toSorted((a, b) => Number(b.key === "sandbox.enabled") - Number(a.key === "sandbox.enabled")),
  );
  const sandboxUnsupported = $derived(env?.os === "windows");
  const INSTALL = /sudo apt-get install [a-z0-9 -]+/;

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

  // What a level that cannot be changed says under the sentence.
  const levelNote = $derived.by((): string | false | undefined => {
    if (scope === "effective") return "Read only. Rules from every level are joined together. A block always wins, then always-ask, then allow. Choose a level above to change something.";
    if (scope === "managed") return layer?.exists ? undefined : "Read only. No managed settings are installed on this computer.";
    if (layer && !layer.parseProblem && !layer.writable) return layer.readOnlyReason ?? "This file cannot be changed here.";
    return false;
  });
</script>

<!-- The dot of a row that asks to be looked at. -->
{#snippet attention()}<span class="rounded-pill bg-warning mt-1.5 size-[calc(var(--spacing)*1.75)]" aria-hidden="true"></span>{/snippet}

<Page title="Permissions">
  {#snippet level()}
    <LevelSentence value={scope} note={levelNote} />
  {/snippet}

  {#if overview.isPending || registry.isPending}
    <LoadingRows rows={5} label="Loading permissions" titled />
  {:else if overview.error}
    <ErrorState message={overview.error.message} detail={overview.error.detail} onretry={() => overview.refetch()} />
  {:else if registry.error}
    <ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} />
  {:else}
    {#if broken}
      <BrokenFile managed={scope === "managed"} />
    {:else}
    {#if modeItems.length > 0}
      <Section title="How sessions start">
        {#each modeItems as item (`${layer?.file.path ?? scope}:${item.key}`)}
          <PermissionSettingRow {item} {scope} file={layer?.file} {editable} project={project?.name ?? null} onchange={change} />
        {/each}
      </Section>
    {/if}

    {#if editable}
      <Section title="Add a rule" plain>
        <Card>
          <form
            class="flex flex-wrap items-center gap-2"
            onsubmit={(event) => {
              event.preventDefault();
              void add();
            }}
          >
            <Segmented label="What the rule does" value={draftList} options={listOptions} onchange={(list) => (draftList = list)} />
            <Input bind:value={() => draftRule, setRule} placeholder="Bash(npm run test *)" aria-label="Rule" spellcheck={false} autocomplete="off" class="min-w-52 flex-1 font-mono text-xs" />
            <Button type="submit" disabled={!draftRule.trim() || changes.busy || preview?.analysis.valid === false}>Add rule</Button>
          </form>
          <!-- What the typed rule would do, said as it is typed. -->
          <div aria-live="polite" class="mt-2.5 text-xs">
            {#if preview}
              <p class={preview.analysis.valid ? "text-fg" : "text-danger-fg"}><CodeText text={preview.explanation} /></p>
              {#each preview.analysis.notes as note (note)}<p class="text-fg-muted mt-1"><CodeText text={note} /></p>{/each}
              {#if preview.analysis.valid && preview.analysis.riskyToAllow && draftList === "allow"}
                <p class="mt-1.5">
                  <Chip tone="warning" class="whitespace-normal">This is broad enough to delete files or send data elsewhere. You will be asked to confirm.</Chip>
                </p>
              {/if}
            {:else}
              <p class="text-fg-muted">A tool name, such as <code>Bash</code>, or with a limit in brackets: <code class="whitespace-nowrap">Read(./.env)</code>. A <code>*</code> matches anything.</p>
            {/if}
          </div>
        </Card>
      </Section>
    {/if}

    {#each lists as group (group.list)}
      {const members = $derived(shown.filter((entry) => entry.list === group.list))}
      <div data-rules={group.list}>
        <Section title={group.title} count={members.length} description={group.description}>
          {#if members.length === 0}
            <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">{scope === "effective" ? group.empty.replace(" at this level", "") : group.empty}</p>
          {/if}
          {#each members as entry (`${entry.index ?? ""}:${entry.rule}`)}
            {const id = $derived(`${place}:${entry.list}:${entry.rule}`)}
            {const hidden = $derived(entry.hidden && !revealedRules.includes(id))}
            {const report = $derived(hidden ? undefined : reportFor(entry))}
            {const invalid = $derived(report?.analysis.valid === false)}
            {const broad = $derived(!invalid && entry.list === "allow" && report?.analysis.riskyToAllow === true)}
            <!-- An exception means something else than its title and list would suggest, so it is said in full. -->
            {const exception = $derived(entry.list !== "allow" && report?.analysis.specifier?.startsWith("!") === true)}
            {#snippet facts()}
              {#if invalid}<Chip tone="danger">Not valid: Claude Code skips it</Chip>{/if}
              {#if broad}<Chip tone="warning">Very broad</Chip>{/if}
              {#if exception}<span class="text-fg-muted basis-full text-xs"><CodeText text={report?.explanation ?? ""} /></span>{/if}
              {#each report?.analysis.notes ?? [] as note (note)}<span class="text-fg-muted basis-full text-xs"><CodeText text={note} /></span>{/each}
            {/snippet}
            {#snippet from()}{entry.scopes.map((level) => levelMark(level, project?.name ?? null)).join(", ")}{/snippet}
            {#snippet show()}
              <Button variant="outline" size="sm" aria-label="Show the rule, including the credential" onclick={() => (revealedRules = [...revealedRules, id])}>Show</Button>
            {/snippet}
            {#snippet more()}
              <RowMenu label={hidden ? "Change, move or remove the hidden rule" : `Change, move or remove ${entry.rule}`} items={menuItems(entry, hidden)} disabled={changes.busy} />
            {/snippet}
            <Row
              title={report?.title ?? (hidden ? "Hidden rule" : entry.rule)}
              titleAside={scope === "effective" ? from : undefined}
              code={hidden ? "••••••••" : report ? entry.rule : undefined}
              meta={invalid || broad || exception || report?.analysis.notes.length ? facts : undefined}
              control={hidden ? show : undefined}
              menu={editable ? more : undefined}
              class="[&_[data-row-title]]:line-clamp-1"
            />
          {/each}
        </Section>
      </div>
    {/each}

    <Section title="Sandbox" description="It limits writing, not reading, and a command can still run outside it: on a second try, or if it cannot start.">
      {#if sandboxUnsupported}
        <div role="alert">
          <Row
            title="Not available on Windows"
            description="Claude Code's sandbox works on macOS, Linux and WSL 2. On Windows itself these settings have no effect. To use it, run Claude Code inside WSL and switch to that environment at the top of the window."
            leading={attention}
          />
        </div>
      {/if}
      {#each sandboxProblems.data ?? [] as problem (problem.id)}
        <!-- The command it names is set as one. -->
        {#snippet said()}
          <span class="text-fg-muted -mt-0.75 block max-w-[68ch] basis-full text-xs text-pretty"><CodeText text={problem.detail.replace(INSTALL, "`$&`")} /></span>
        {/snippet}
        <div role="alert">
          <Row title={problem.title} meta={said} leading={attention} />
        </div>
      {/each}
      {#if sandboxProblems.error}
        <div role="alert" data-failed>
          <Row title="The sandbox was not checked" description={`Whether it can run here could not be found out. ${sandboxProblems.error.message}`} leading={attention} />
        </div>
      {/if}
      {#if sandboxItems.length === 0}
        <p class="text-fg-muted min-h-row px-row-x py-row-y flex items-center text-xs">Your version of Claude Code reports no sandbox settings.</p>
      {/if}
      {#each sandboxItems as item (`${layer?.file.path ?? scope}:${item.key}`)}
        <PermissionSettingRow {item} {scope} file={layer?.file} {editable} project={project?.name ?? null} onchange={change} />
      {/each}
    </Section>
    {/if}
  {/if}
</Page>

{#if target}
  <ChangeRuleDialog {target} revision={layer?.revision ?? null} onclose={() => (changing = null)} />
{/if}
