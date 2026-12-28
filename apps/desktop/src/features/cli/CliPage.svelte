<script lang="ts">
  import { untrack } from "svelte";
  import Search from "@lucide/svelte/icons/search";
  import { toast } from "svelte-sonner";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import { Button, Chip, CopyButton, EmptyState, ErrorState, Input, LoadingRows, Notice, Page, Row, Section, Segmented, StringList, Switch } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { type CapabilityEntry, type JsonValue, type ShellKind, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { useEnvironments } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { controlFor } from "./controls";
  import { type Typed, fill } from "./positionals";
  import SavedSetups from "./SavedSetups.svelte";
  import type { Setup } from "./setups";

  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["cli-command", "cli-option", "cli-argument"] }), {
    staleTime: 5 * 60_000,
  });
  const environments = useEnvironments();
  const env = $derived(environments.data?.find((item) => item.id === session.environment));

  const commands = $derived((registry.data?.entries ?? []).filter((entry) => entry.kind === "cli-command"));
  const allOptions = $derived((registry.data?.entries ?? []).filter((entry) => entry.kind === "cli-option"));

  // Which command is shown, as its path joined by spaces ("" = claude itself).
  const commandKey = $derived(router.location.query.command ?? "");
  const commandPath = $derived(commandKey === "" ? [] : commandKey.split(" "));
  const command = $derived(commands.find((entry) => entry.commandPath.join(" ") === commandKey));
  const options = $derived(allOptions.filter((entry) => entry.commandPath.join(" ") === commandKey && entry.name !== "--help"));

  let search = $state(router.location.query.q ?? "");
  // Search can ask for a flag while this page is already open. The request is
  // taken out of the address once applied, so that asking again is noticed.
  $effect(() => {
    const wanted = router.location.query.q;
    if (wanted === undefined) return;
    search = wanted;
    untrack(() => router.replaceQuery({ q: undefined }));
  });
  let commandSearch = $state("");
  let onlyChosen = $state(false);
  let composerHeight = $state(0);
  let typed = $state<Typed>({});

  // Chosen options for the current command: registry id -> value.
  let selections = $state<Record<string, JsonValue>>({});
  // The shell the command will be pasted into decides the quoting.
  let shellChoice = $state<ShellKind | null>(null);
  const shell = $derived<ShellKind>(shellChoice ?? (env?.os === "windows" ? "powershell" : "posix"));

  // A saved command for another command is filled in once that one is shown.
  let waiting: Setup | null = null;
  function fillFrom(setup: Setup) {
    selections = { ...setup.options };
    typed = { ...setup.arguments };
    if (setup.shell) shellChoice = setup.shell;
  }
  $effect(() => {
    const key = commandKey;
    untrack(() => {
      selections = {};
      typed = {};
      if (waiting?.command === key) fillFrom(waiting);
      waiting = null;
    });
  });
  function use(setup: Setup) {
    if (setup.command === commandKey) return fillFrom(setup);
    waiting = setup;
    router.navigate("launch", { command: setup.command || undefined });
  }

  function set(id: string, value: JsonValue | undefined) {
    const next = { ...selections };
    if (value === undefined || value === false || (Array.isArray(value) && value.length === 0)) delete next[id];
    else next[id] = value;
    selections = next;
  }

  const visible = $derived(
    options.filter((entry) => {
      if (onlyChosen && !(entry.id in selections)) return false;
      const needle = search.trim().toLowerCase();
      if (!needle) return true;
      return entry.name.toLowerCase().includes(needle) || entry.aliases.some((alias) => alias.toLowerCase().includes(needle)) || entry.description.toLowerCase().includes(needle);
    }),
  );

  const visibleCommands = $derived(
    commands
      .filter((entry) => entry.name.toLowerCase().includes(commandSearch.trim().toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name)),
  );

  // What the command takes by position. Without an installed Claude Code to
  // ask, `claude` itself still takes a prompt.
  const positionals = $derived(
    command?.positionals?.length ? command.positionals : commandKey === "" ? [{ name: "prompt", required: false, repeatable: false }] : [],
  );
  const filled = $derived(fill(positionals, typed));
  const argumentHelp = (name: string) =>
    (registry.data?.entries ?? []).find((entry) => entry.kind === "cli-argument" && entry.name === name && entry.commandPath.join(" ") === commandKey)?.description;

  const composed = useCommand("cli_compose", () => ({
    environment: session.environment,
    commandPath,
    selections: Object.entries(selections).map(([id, value]) => ({ id, value })),
    positionals: filled.values,
    shell,
  }));

  const helpSource = (entry: CapabilityEntry) => entry.sources.some((source) => source.kind === "cli-help");
</script>

<Page
  title="Launch options"
  description="The flags your installed Claude Code accepts, read from its own help. Choose what you need and copy the command."
  wide
>
  {#snippet toolbar()}
    <Segmented
      label="Shell"
      size="sm"
      value={shell}
      options={[
        { value: "posix", label: "Bash / zsh" },
        { value: "powershell", label: "PowerShell" },
        { value: "cmd", label: "Command Prompt" },
      ]}
      onchange={(next) => (shellChoice = next)}
    />
    <div class="flex-1"></div>
    <label class="text-fg-muted flex items-center gap-2">
      <Switch size="sm" checked={onlyChosen} onCheckedChange={(checked) => (onlyChosen = checked)} />
      Only chosen
    </label>
    <div class="relative">
      <Search class="text-fg-subtle pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2" />
      <Input type="search" bind:value={search} placeholder="Filter options" aria-label="Filter options" class="w-56 pl-8" />
    </div>
  {/snippet}

  {#if registry.isPending}
    <p class="text-fg-muted" role="status" aria-busy="true">
      Reading the options of Claude Code{env ? ` for ${env.label}` : ""}. The first time takes longer, in WSL up to a minute.
    </p>
    <LoadingRows rows={6} label="Discovering launch options" />
  {:else if registry.error}
    <ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} />
  {:else}
    <!-- The command being built stays in view while options are chosen, where the window is tall enough to leave room for the options. -->
    <div bind:clientHeight={composerHeight} class="bg-surface rounded-surface shadow-raised top-0 z-10 flex flex-col gap-2 border-[length:var(--border-w)] p-3 [@media(min-height:44rem)]:sticky">
      <div class="flex items-start gap-2">
        <pre class="bg-sunken text-fg rounded-control min-h-9 min-w-0 flex-1 overflow-x-auto px-3 py-2 font-mono text-xs leading-5 whitespace-pre-wrap">{composed.data?.commandLine ?? `claude${commandKey ? ` ${commandKey}` : ""}`}</pre>
        <!-- Nothing to copy while the command is being built or could not be. -->
        <CopyButton text={composed.data?.commandLine ?? ""} label="Copy" variant="default" size="default" disabled={!composed.data} />
        <Button variant="ghost" disabled={Object.keys(selections).length === 0 && filled.values.length === 0} onclick={() => ((selections = {}), (typed = {}))}>Clear</Button>
      </div>
      {#each positionals as positional (positional.name)}
        {const value = $derived(typed[positional.name])}
        {const label = $derived(positional.name === "prompt" ? "Prompt" : positional.name)}
        {const hint = $derived(positional.name === "prompt" ? "Optional prompt to start with" : `${positional.name}${positional.required ? " (needed)" : " (optional)"}`)}
        {#if positional.repeatable}
          <StringList
            items={Array.isArray(value) ? value : []}
            label={label}
            mono
            placeholder={hint}
            empty={`No ${positional.name} yet. Add one or more.`}
            onchange={(items) => (typed = { ...typed, [positional.name]: items })}
          />
        {:else}
          <Input
            value={typeof value === "string" ? value : ""}
            oninput={(event) => (typed = { ...typed, [positional.name]: (event.currentTarget as HTMLInputElement).value })}
            placeholder={hint}
            aria-label={label}
            title={argumentHelp(positional.name)}
          />
        {/if}
      {/each}
      {#if filled.missing.length > 0}
        <p class="text-fg-muted text-xs">Still needed before the command will run: {filled.missing.join(", ")}.</p>
      {/if}
      {#if filled.gaps.length > 0}
        <Notice tone="warning">Fill in {filled.gaps.join(", ")} too, or the values after it take its place.</Notice>
      {/if}
      {#each composed.data?.warnings ?? [] as warning (warning.code + warning.message)}
        <Notice tone={warning.severity === "danger" ? "danger" : warning.severity === "warning" ? "warning" : "info"}>{warning.message}</Notice>
      {/each}
      {#if composed.error}
        <Notice tone="warning">{composed.error.message}</Notice>
      {/if}
    </div>

    <SavedSetups current={{ command: commandKey, options: selections, arguments: typed, shell }} onuse={use} />

    <!-- In a narrow window the commands sit above their options. -->
    <div class="flex flex-col gap-8 md:flex-row md:items-start">
      <nav aria-label="Commands" class="top-36 flex w-full shrink-0 flex-col gap-2 md:w-56 [@media(min-height:44rem)]:md:sticky">
        <Input type="search" bind:value={commandSearch} placeholder="Find a command" aria-label="Find a command" />
        <!-- Short enough to be seen to its end while it stays in place. -->
        <ul class="flex max-h-40 flex-col gap-px overflow-y-auto md:max-h-[max(10rem,calc(100dvh-25rem))]">
          {#each visibleCommands as entry (entry.id)}
            {const key = $derived(entry.commandPath.join(" "))}
            {const count = $derived(allOptions.filter((option) => option.commandPath.join(" ") === key && option.name !== "--help").length)}
            <li>
              <a
                href={router.href("launch", { command: key || undefined })}
                aria-current={key === commandKey ? "page" : undefined}
                class={cn(
                  "rounded-control flex items-center gap-2 px-2.5 py-1.5 font-mono text-xs transition-colors",
                  key === commandKey ? "bg-selected text-fg" : "text-fg-muted hover:bg-hover hover:text-fg",
                )}
              >
                <span class="min-w-0 flex-1 truncate">{entry.name}</span>
                {#if count > 0}<span class="text-fg-subtle tabular-nums">{count}</span>{/if}
              </a>
            </li>
          {/each}
        </ul>
      </nav>

      <!-- A control reached by keyboard is scrolled clear of the command that stays above it. -->
      <div
        class="w-full min-w-0 md:flex-1 [&_:is(a,button,input,select,textarea,summary,[tabindex])]:scroll-mt-[calc(var(--composer-h)+1.5rem)]"
        style:--composer-h="{composerHeight}px"
      >
        {#if !command}
          <EmptyState title="That command was not found" description="It may not exist in the installed version. Choose a command from the list." />
        {:else}
          <Section title={command.name} description={command.description || undefined}>
            {#if visible.length === 0}
              <EmptyState
                title={options.length === 0 ? "This command has no options" : "No options match"}
                description={options.length === 0 ? "Run it as shown above." : "Clear the filter to see every option."}
              />
            {/if}
            {#each visible as entry (entry.id)}
              {const kind = $derived(controlFor(entry.value))}
              {const chosen = $derived(entry.id in selections)}
              {const value = $derived(selections[entry.id])}
              {#snippet listEditor()}
                <StringList
                  items={Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : []}
                  label={entry.name}
                  mono
                  placeholder={entry.value?.placeholder ?? "Add a value"}
                  empty="None chosen. Add one or more values."
                  onchange={(items) => set(entry.id, items)}
                />
              {/snippet}
              <Row title={entry.name} description={entry.description} class={cn(chosen && "bg-selected")} below={kind === "list" ? listEditor : undefined}>
                {#snippet meta()}
                  {#each entry.aliases as alias (alias)}<Chip mono>{alias}</Chip>{/each}
                  {#if entry.value?.placeholder}<Chip mono title="The kind of value this option takes">&lt;{entry.value.placeholder}&gt;</Chip>{/if}
                  {#if entry.value?.default !== undefined && entry.value.default !== null}<Chip>Default: {String(entry.value.default)}</Chip>{/if}
                  {#if !helpSource(entry)}
                    <Chip tone="info" title="Described in Anthropic's documentation but not listed by your installed version's --help. It may be hidden, or belong to a newer version.">
                      From documentation only
                    </Chip>
                  {/if}
                  {#if entry.deprecated}<Chip tone="warning" title={entry.deprecated}>Deprecated</Chip>{/if}
                  {#if entry.status === "experimental"}<Chip tone="info">Experimental</Chip>{/if}
                  {#if entry.securitySensitive}<Chip tone="warning" title="This option affects what Claude may do without asking">Affects safety</Chip>{/if}
                  {#if entry.envVar}<Chip mono title="Equivalent environment variable">{entry.envVar}</Chip>{/if}
                {/snippet}
                {#snippet control()}
                  {#if kind === "flag"}
                    <Switch aria-label={entry.name} checked={chosen} onCheckedChange={(checked) => set(entry.id, checked ? true : undefined)} />
                  {:else if kind === "flag-value"}
                    {#if chosen}
                      <Input
                        class="w-44 font-mono text-xs"
                        aria-label={`Value for ${entry.name} (optional)`}
                        placeholder={entry.value?.placeholder ?? "optional value"}
                        value={typeof value === "string" ? value : ""}
                        onchange={(event) => set(entry.id, (event.currentTarget as HTMLInputElement).value.trim() || null)}
                      />
                    {/if}
                    <Switch aria-label={entry.name} checked={chosen} onCheckedChange={(checked) => set(entry.id, checked ? null : undefined)} />
                  {:else if kind === "list"}
                    <span class="text-fg-muted tabular-nums">{Array.isArray(value) ? `${value.length} chosen` : ""}</span>
                  {:else}
                    <InlineValue
                      kind={kind === "choice" ? "choice" : kind === "number" ? "number" : "text"}
                      spec={entry.value}
                      {value}
                      label={entry.name}
                      onchange={(next) => set(entry.id, next)}
                    />
                  {/if}
                {/snippet}
              </Row>
            {/each}
          </Section>
          <p class="text-fg-muted mt-3 text-xs">
            This builds a command for you to run in your own terminal. ClaudeCodeToys does not start Claude Code sessions.
            {#if command.docUrl}
              {const url = $derived(command.docUrl)}
              <button type="button" class="text-brand-fg hover:underline" onclick={() => void backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: url }))}>Open the CLI reference</button>
            {/if}
          </p>
        {/if}
      </div>
    </div>
  {/if}
</Page>
