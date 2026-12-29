<script lang="ts">
  import { tick, untrack } from "svelte";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Search from "@lucide/svelte/icons/search";
  import { toast } from "svelte-sonner";
  import { isModeList, valueWords } from "@/components/value/describe";
  import InlineValue from "@/components/value/InlineValue.svelte";
  import {
    Button,
    Card,
    Chip,
    CodeText,
    Command,
    CommandEmpty,
    CommandInput,
    CommandItem,
    CommandList,
    CopyButton,
    ErrorState,
    Input,
    Label,
    LoadingRows,
    Page,
    Popover,
    PopoverContent,
    PopoverTrigger,
    Row,
    Section,
    Segmented,
    StringList,
    Switch,
  } from "@/design-system";
  import { type CapabilityEntry, type JsonValue, type ShellKind, backend } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { useEnvironments } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { controlFor } from "./controls";
  import { cn } from "@/lib/cn";
  import { type Typed, fill, positionalWords } from "./positionals";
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
  let choosing = $state(false);
  $effect(() => {
    if (choosing) commandSearch = "";
  });
  function choose(key: string) {
    choosing = false;
    router.navigate("launch", { command: key || undefined });
  }
  let onlyChosen = $state(false);
  let composerHeight = $state(0);
  let typed = $state<Typed>({});
  // The repeatable options whose list was opened here. One with values is open anyway.
  let listsOpen = $state<Record<string, boolean>>({});

  /** Opens or closes the list of a repeatable option that has no values. */
  async function toggleList(id: string, event: MouseEvent) {
    const row = (event.currentTarget as HTMLElement).closest("[data-row]");
    listsOpen = { ...listsOpen, [id]: !listsOpen[id] };
    if (!listsOpen[id]) return;
    await tick();
    row?.querySelector<HTMLInputElement>("[data-row-below] input")?.focus();
  }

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
      listsOpen = {};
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
  // One plain value, such as the prompt, belongs with the command it completes; more get a card of their own.
  const lone = $derived(positionals.length === 1 && !positionals[0]!.repeatable ? positionals[0]! : null);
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
  const optionCount = (key: string) => allOptions.filter((option) => option.commandPath.join(" ") === key && option.name !== "--help").length;
  // The help marks names with backquotes, which a row does not set apart.
  const plain = (text: string) => text.replaceAll("`", "");
</script>

{#snippet line(text: string, tone: "info" | "warning" | "danger", role: "alert" | "status")}
  <p {role}>
    <Chip {tone} class="items-baseline whitespace-normal"><span class="min-w-0 wrap-anywhere"><CodeText {text} /></span></Chip>
  </p>
{/snippet}

{#snippet field(positional: (typeof positionals)[number])}
  {const value = $derived(typed[positional.name])}
  {const label = $derived(positionalWords(positional.name))}
  {const help = $derived(argumentHelp(positional.name))}
  <!-- The name the command itself uses is in the hover text. -->
  {const technical = $derived(help ? `${positional.name}: ${help}` : positional.name)}
  {const prompt = $derived(positional.name === "prompt" && !positional.repeatable)}
  <div class="flex min-w-0 flex-col gap-1.5 [&_p:empty]:hidden" title={technical}>
    <!-- The prompt's box says what it is for by itself. -->
    {#if !prompt}
      <div class="flex flex-wrap items-baseline gap-x-2">
        {#if positional.repeatable}
          <span class="text-fg font-medium">{label}</span>
        {:else}
          <Label for={`argument-${positional.name}`} class="text-fg font-medium">{label}</Label>
        {/if}
        <span id={`argument-${positional.name}-need`} class="text-fg-subtle text-xs">{positional.required ? "needed" : "optional"}</span>
      </div>
    {/if}
    {#if positional.repeatable}
      <StringList
        items={Array.isArray(value) ? value : []}
        {label}
        mono
        placeholder="Add a value"
        empty=""
        onchange={(items) => (typed = { ...typed, [positional.name]: items })}
      />
    {:else}
      <Input
        id={`argument-${positional.name}`}
        value={typeof value === "string" ? value : ""}
        oninput={(event) => (typed = { ...typed, [positional.name]: (event.currentTarget as HTMLInputElement).value })}
        placeholder={prompt ? "Optional prompt to start with" : undefined}
        aria-label={prompt ? label : undefined}
        aria-describedby={prompt ? undefined : `argument-${positional.name}-need`}
      />
    {/if}
  </div>
{/snippet}

<Page title="Launch options" description="The options your installed Claude Code can start with; choose what you need and copy the command.">
  {#snippet toolbar()}
    {#if registry.data}
      <Popover bind:open={choosing}>
        <PopoverTrigger>
          {#snippet child({ props })}
            <Button {...props} variant="outline" class="max-w-full">
              <span class="text-fg-muted">Command</span>
              <code class="min-w-0 truncate font-mono">{command?.name ?? `claude ${commandKey}`}</code>
              <ChevronDown class="text-fg-icon" />
            </Button>
          {/snippet}
        </PopoverTrigger>
        <PopoverContent align="start" class="w-80 max-w-[calc(100vw-2rem)] p-0" aria-label="Commands">
          <Command shouldFilter={false} label="Commands">
            <CommandInput bind:value={commandSearch} placeholder="Find a command" aria-label="Find a command" aria-controls="launch-commands" />
            <CommandList id="launch-commands" class="max-h-72">
              <CommandEmpty>No command matches.</CommandEmpty>
              {#each visibleCommands as entry (entry.id)}
                {const key = $derived(entry.commandPath.join(" "))}
                {const count = $derived(optionCount(key))}
                <CommandItem value={entry.id} data-checked={key === commandKey} aria-current={key === commandKey ? "page" : undefined} onSelect={() => choose(key)}>
                  <span class="min-w-0 flex-1 truncate font-mono text-xs">{entry.name}</span>
                  {#if count > 0}<span class="text-fg-subtle text-xs tabular-nums">{count}</span>{/if}
                </CommandItem>
              {/each}
            </CommandList>
          </Command>
        </PopoverContent>
      </Popover>
      <!-- What the chosen command does stands with the choice of it. -->
      {#if command && plain(command.description)}
        <p class="text-fg-muted max-w-[68ch] basis-full text-xs">{plain(command.description)}</p>
      {/if}
    {/if}
  {/snippet}

  {#if registry.isPending}
    <p class="text-fg-muted px-row-x" role="status" aria-label="Loading launch options" aria-busy="true">
      Reading the options of Claude Code{env ? ` for ${env.label}` : ""}. The first time takes longer, in WSL up to a minute.
    </p>
    <!-- The shape of the card the command is built in, so that nothing jumps. -->
    <div class="bg-surface rounded-surface shadow-control px-row-x py-row-y flex flex-col gap-3 border-[length:var(--border-w)]" aria-hidden="true">
      <div class="flex items-center gap-3">
        <div class="bg-hover rounded-control h-8 flex-1 animate-pulse"></div>
        <div class="bg-hover rounded-control h-control w-20 animate-pulse"></div>
      </div>
      <div class="bg-hover rounded-control h-control-sm w-3/5 animate-pulse"></div>
      <div class="bg-hover rounded-control h-control animate-pulse opacity-60"></div>
    </div>
    <LoadingRows rows={6} label="Discovering launch options" />
  {:else if registry.error}
    <ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} />
  {:else}
    <!--
      The command being built stays in view while options are chosen, where the
      window is tall enough to leave room for the options. What sticks is this
      wrapper: its own ground hides the rows that pass above and around the card.
    -->
    <div bind:clientHeight={composerHeight} class="bg-sheet top-0 z-10 -mx-1 -my-2 px-1 py-2 in-data-slim:top-(--page-bar) [@media(min-height:44rem)]:sticky">
      <div class="bg-surface rounded-surface shadow-control px-row-x py-row-y flex flex-col gap-3 border-[length:var(--border-w)]" data-composer>
        <div class="flex items-start gap-3">
          <!-- The clear border is what forced colours draws round the command. -->
          <pre class="bg-sunken text-fg rounded-control border-[length:var(--border-w)] border-transparent min-h-8 min-w-0 flex-1 px-3 py-1.5 font-mono text-xs leading-5 wrap-anywhere whitespace-pre-wrap">{composed.data?.commandLine ?? `claude${commandKey ? ` ${commandKey}` : ""}`}</pre>
          <!-- Nothing to copy while the command is being built or could not be. -->
          <CopyButton text={composed.data?.commandLine ?? ""} label="Copy" variant="default" size="default" disabled={!composed.data} />
        </div>
        <div class="flex flex-wrap items-center gap-3">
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
          <Button variant="ghost" size="sm" class="ml-auto" disabled={Object.keys(selections).length === 0 && filled.values.length === 0} onclick={() => ((selections = {}), (typed = {}), (listsOpen = {}))}>
            Clear
          </Button>
        </div>
        {#if lone}{@render field(lone)}{/if}
        {#if filled.missing.length > 0}
          <p class="text-fg-muted text-xs">Still needed before the command will run: {filled.missing.map(positionalWords).join(", ")}.</p>
        {/if}
        {#if filled.gaps.length > 0}
          {@render line(`Fill in ${filled.gaps.map(positionalWords).join(", ")} too, or the values after it take its place.`, "warning", "alert")}
        {/if}
        {#each composed.data?.warnings ?? [] as warning (warning.code + warning.message)}
          {@render line(warning.message, warning.severity, warning.severity === "info" ? "status" : "alert")}
        {/each}
        {#if composed.error}
          {@render line(composed.error.message, "warning", "alert")}
        {/if}
      </div>
    </div>

    <!-- A control reached by keyboard is scrolled clear of the command that stays above it. -->
    <div
      class="gap-section flex min-w-0 flex-col [&_:is(a,button,input,select,textarea,summary,[tabindex])]:scroll-mt-[calc(var(--composer-h)+1.5rem)]"
      style:--composer-h="{composerHeight}px"
    >
      {#if positionals.length > 0 && !lone}
        <Card class="flex flex-col gap-3">
          {#each positionals as positional (positional.name)}
            {@render field(positional)}
          {/each}
        </Card>
      {/if}

      <SavedSetups current={{ command: commandKey, options: selections, arguments: typed, shell }} onuse={use} />

      <div class="flex min-w-0 flex-col gap-3">
        {#if !command}
          <Card class="py-12 text-center">
            <h2 class="text-fg font-medium">That command was not found</h2>
            <p class="text-fg-muted mt-1 text-xs">It may not exist in the installed version. Choose another command above.</p>
          </Card>
        {:else}
          <Section title="Options" count={visible.length} plain>
            <div class="px-row-x flex flex-wrap items-center gap-3">
              <div class="relative min-w-48 flex-1">
                <Search class="text-fg-icon size-icon-sm pointer-events-none absolute top-1/2 left-3 -translate-y-1/2" aria-hidden="true" />
                <Input type="search" bind:value={search} placeholder="Search options" aria-label="Filter options" class="bg-surface pl-9" />
              </div>
              <label class="text-fg-muted flex items-center gap-2">
                <Switch size="sm" checked={onlyChosen} onCheckedChange={(checked) => (onlyChosen = checked)} />
                Only chosen
              </label>
            </div>

            <div class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" data-rows>
              {#if visible.length === 0}
                <p class="text-fg-muted px-row-x py-row-y">
                  {options.length === 0
                    ? "This command has no options. Run it as shown above."
                    : onlyChosen && Object.keys(selections).length === 0
                      ? "Nothing is chosen yet."
                      : "No options match. Clear the filter to see every option."}
                </p>
              {/if}
              {#each visible as entry (entry.id)}
                {const kind = $derived(controlFor(entry.value))}
                {const chosen = $derived(entry.id in selections)}
                {const value = $derived(selections[entry.id])}
                {#snippet listEditor()}
                  <div title={entry.value?.placeholder ?? undefined}>
                    <StringList
                      items={Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : []}
                      label={entry.name}
                      mono
                      placeholder="Add a value"
                      empty=""
                      onchange={(items) => set(entry.id, items)}
                    />
                  </div>
                {/snippet}
                {const code = $derived(entry.value?.placeholder ?? undefined)}
                {const said = $derived(plain(entry.description))}
                {const unlisted = $derived(!helpSource(entry))}
                {#snippet source()}
                  <p class="text-fg-muted text-xs">Listed in Anthropic's documentation, not in your Claude Code's help. It may be hidden, or belong to a newer version.</p>
                {/snippet}
                {const extra = $derived(
                  (entry.value?.default !== undefined && entry.value.default !== null) ||
                    !!entry.deprecated ||
                    entry.status === "experimental" ||
                    entry.securitySensitive ||
                    !!entry.envVar,
                )}
                <!-- The short forms stand beside the name. -->
                {#snippet word()}
                  {#if entry.aliases.length > 0}<span class="font-mono">{entry.aliases.join(", ")}</span>{/if}
                  {#if chosen}<span class={cn(entry.aliases.length > 0 && "ml-2")}>Chosen</span>{/if}
                {/snippet}
                {#snippet meta()}
                  {#if entry.value?.default !== undefined && entry.value.default !== null}<Chip>Default: {isModeList(entry.value.accepted) ? valueWords(String(entry.value.default), entry.value.accepted) : String(entry.value.default)}</Chip>{/if}
                  {#if entry.deprecated}<Chip tone="warning" title={entry.deprecated}>Deprecated</Chip>{/if}
                  {#if entry.status === "experimental"}<Chip>Experimental</Chip>{/if}
                  {#if entry.securitySensitive}<Chip tone="warning" title="This option affects what Claude may do without asking">Affects safety</Chip>{/if}
                  {#if entry.envVar}<Chip mono title="Equivalent environment variable">{entry.envVar}</Chip>{/if}
                {/snippet}
                <!-- The list belongs to the name above it: no line between the two. -->
                <Row
                  class="[&_p:empty]:hidden"
                  joined
                  title={entry.name}
                  mono
                  description={said || (unlisted ? "No description yet. Listed in Anthropic's documentation, not in your Claude Code's help." : undefined)}
                  details={unlisted && said ? source : undefined}
                  titleAside={chosen || entry.aliases.length > 0 ? word : undefined}
                  meta={extra ? meta : undefined}
                  below={kind === "list" && (chosen || listsOpen[entry.id]) ? listEditor : undefined}
                >
                  {#snippet control()}
                    {#if kind === "flag"}
                      <Switch aria-label={entry.name} checked={chosen} onCheckedChange={(checked) => set(entry.id, checked ? true : undefined)} />
                    {:else if kind === "flag-value"}
                      {#if chosen}
                        <Input
                          class="w-44 font-mono text-xs"
                          aria-label={`Value for ${entry.name} (optional)`}
                          placeholder="Not set"
                          title={code}
                          value={typeof value === "string" ? value : ""}
                          onchange={(event) => set(entry.id, (event.currentTarget as HTMLInputElement).value.trim() || null)}
                        />
                      {/if}
                      <Switch aria-label={entry.name} checked={chosen} onCheckedChange={(checked) => set(entry.id, checked ? null : undefined)} />
                    {:else if kind === "list"}
                      {#if Array.isArray(value)}
                        <span class="text-fg-muted tabular-nums">{value.length} chosen</span>
                      {:else}
                        <Button
                          variant="outline"
                          size="sm"
                          aria-expanded={listsOpen[entry.id] === true}
                          aria-label={listsOpen[entry.id] ? `Close the values of ${entry.name}` : `Add a value for ${entry.name}`}
                          onclick={(event: MouseEvent) => void toggleList(entry.id, event)}
                        >
                          {listsOpen[entry.id] ? "Close" : "Add"}
                        </Button>
                      {/if}
                    {:else}
                      <!-- The box says "Not set" like any other; the code word of its value is the hover text. -->
                      <span class="contents" title={code}>
                        <InlineValue
                          kind={kind === "choice" ? "choice" : kind === "number" ? "number" : "text"}
                          spec={entry.value ? { ...entry.value, placeholder: null } : entry.value}
                          {value}
                          label={entry.name}
                          words={isModeList(entry.value?.accepted ?? [])}
                          onchange={(next) => set(entry.id, next)}
                        />
                      </span>
                    {/if}
                  {/snippet}
                </Row>
              {/each}
            </div>
          </Section>
          <p class="text-fg-muted px-row-x text-xs">
            This builds a command for you to run in your own terminal. ClaudeCodeToys does not start Claude Code sessions.
            {#if command.docUrl}
              {const url = $derived(command.docUrl)}
              <button type="button" class="text-brand-fg min-h-6 hover:underline" onclick={() => void backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: url }))}>Open the CLI reference</button>
            {/if}
          </p>
        {/if}
      </div>
    </div>
  {/if}
</Page>
