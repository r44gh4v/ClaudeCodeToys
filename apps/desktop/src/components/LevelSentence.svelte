<!--
  "Applying settings for [you, in every project] on [This computer]": which of
  several files a page shows and changes, and on which computer. It stands in
  the `level` slot of a Page, outside anything that waits for data, so that
  the focus stays on it while the page reloads.

    <LevelSentence value={scope} />

  - `value` is the level shown. By default choosing writes `?scope=` into the
    address; `scopeFromQuery` reads it back. `onchange` does it otherwise.
  - `scopes` are the choices offered, in order; `fallback` is the one that
    needs no `?scope=`.
  - `lead` replaces the first words, for a page that says something else.
  - `files` gives the second line of a choice, where the page does not work on
    the settings files (MCP servers, plugins).
  - Choices that cannot be changed get a note that says so; `note` replaces
    its words, or `false` leaves it to the page.
  With no project chosen the project choices stay in the menu and say what to
  do. The switch of computer asks about unsaved text, as the title bar does.
-->
<script lang="ts" module>
  import type { ScopeChoice } from "@/design-system";

  /** Reads the level from the address, falling back to one that is usable. */
  export function scopeFromQuery(value: string | undefined, hasProject: boolean, allowed: readonly ScopeChoice[], fallback: ScopeChoice = "user"): ScopeChoice {
    const wanted = allowed.find((scope) => scope === value);
    if (!wanted) return fallback;
    if ((wanted === "project" || wanted === "local") && !hasProject) return fallback;
    return wanted;
  }
</script>

<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Lock from "@lucide/svelte/icons/lock";
  import EnvironmentItems from "@/components/EnvironmentItems.svelte";
  import { Button, DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger, scopeSentence, unavailableEntry } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { useCommand } from "@/lib/query";
  import { router } from "@/navigation/router.svelte";
  import { useEnvironments, useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";

  interface Props {
    value: ScopeChoice;
    scopes?: readonly ScopeChoice[];
    fallback?: ScopeChoice;
    onchange?: (next: ScopeChoice) => void;
    lead?: string;
    files?: Partial<Record<ScopeChoice, string>>;
    note?: string | false;
  }

  let { value, scopes = ["user", "project", "local", "managed", "effective"], fallback = "user", onchange, lead, files, note }: Props = $props();

  const environments = useEnvironments();
  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  // The pages that have levels ask for this as well: one answer serves both.
  const overview = useCommand("settings_overview", () => ({ environment: session.environment, projectRoot: project?.path ?? null }), {
    enabled: () => !projects.isPending,
  });
  const environment = $derived(environments.data?.find((env) => env.id === session.environment)?.label ?? "…");

  const needsProject = (scope: ScopeChoice) => (scope === "project" || scope === "local") && !project;

  /** The second line of a choice: the file it writes, or why it cannot be chosen. */
  function second(scope: ScopeChoice): string {
    if (needsProject(scope)) return "Choose a project first, in the title bar.";
    const given = files?.[scope];
    if (given !== undefined) return given;
    if (scope === "effective") return "All your files together";
    const found = overview.data?.layers.filter((layer) => layer.scope === scope) ?? [];
    if (scope === "managed") {
      return (
        found
          .filter((layer) => layer.exists)
          .map((layer) => layer.file.path)
          .join(", ") || "Set by your organisation"
      );
    }
    return found[0]?.file.path ?? "";
  }

  const sentence = (scope: ScopeChoice) => scopeSentence(scope, project?.name ?? null);
  const entry = (scope: ScopeChoice) => {
    const words = sentence(scope) + (scope === "managed" ? " (read only)" : "");
    return words.charAt(0).toUpperCase() + words.slice(1);
  };

  // "Applying" would not be true of a choice that changes nothing.
  const words = $derived(lead ?? (value === "managed" ? "Showing settings from" : value === "effective" ? "Showing" : "Applying settings for"));
  const readOnly = $derived(
    note === false
      ? ""
      : (note ??
          (value === "managed"
            ? "Read only. Your organisation sets these, and they always win."
            : value === "effective"
              ? "Read only. This is all your files combined. Choose a level above to change something."
              : "")),
  );

  function choose(next: string) {
    const scope = scopes.find((item) => item === next);
    if (!scope || needsProject(scope) || scope === value) return;
    if (onchange) onchange(scope);
    else router.replaceQuery({ scope: scope === fallback ? undefined : scope });
  }

  const trigger = "h-control text-fg max-w-full min-w-0 gap-2 pr-2 pl-2.75 font-medium";
</script>

<div class="flex flex-col">
  <div class="text-fg-muted flex flex-wrap items-center gap-2" role="group" aria-label={`${words} ${sentence(value)}, on ${environment}`}>
    <span>{words}</span>
    <DropdownMenu>
      <DropdownMenuTrigger>
        {#snippet child({ props })}
          <Button {...props} variant="outline" class={cn(trigger)} data-level>
            <span class="sr-only">Settings for:</span>
            <span class="truncate">{sentence(value)}</span>
            <ChevronDown class="text-fg-subtle size-icon" />
          </Button>
        {/snippet}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" class="w-80 max-w-[calc(100vw-var(--spacing)*8)]" aria-label="Level">
        <DropdownMenuRadioGroup bind:value={() => value, choose}>
          {#each scopes as scope (scope)}
            {const off = $derived(needsProject(scope))}
            <DropdownMenuRadioItem value={scope} closeOnSelect={!off} {@attach unavailableEntry(off)}>
              <span class="min-w-0 flex-1">
                <span class={cn("block", off && "text-fg-muted")}>{entry(scope)}</span>
                <span class={cn("text-fg-subtle text-caption block wrap-anywhere", !off && scope !== "effective" && "font-mono")}>{second(scope)}</span>
              </span>
            </DropdownMenuRadioItem>
          {/each}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
    <!-- "on" goes to the next line together with the computer it names. -->
    <span class="inline-flex max-w-full min-w-0 items-center gap-2">
      <span>on</span>
      <DropdownMenu>
        <DropdownMenuTrigger>
          {#snippet child({ props })}
            <Button {...props} variant="outline" class={cn(trigger)}>
              <span class="sr-only">On computer:</span>
              <span class="truncate">{environment}</span>
              <ChevronDown class="text-fg-subtle size-icon" />
            </Button>
          {/snippet}
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" class="w-72">
          <EnvironmentItems />
        </DropdownMenuContent>
      </DropdownMenu>
    </span>
  </div>
  <!-- There before it has words, so that a screen reader hears them arrive. -->
  <p class={readOnly ? "text-fg-muted mt-3 flex items-start gap-2 text-xs" : "sr-only"} role="status">
    {#if readOnly}<Lock class="text-fg-subtle size-icon-sm mt-0.5 shrink-0" aria-hidden="true" />{readOnly}{/if}
  </p>
</div>
