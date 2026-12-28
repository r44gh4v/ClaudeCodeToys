<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import ChevronsUpDown from "@lucide/svelte/icons/chevrons-up-down";
  import Folder from "@lucide/svelte/icons/folder";
  import Monitor from "@lucide/svelte/icons/monitor";
  import Search from "@lucide/svelte/icons/search";
  import Terminal from "@lucide/svelte/icons/terminal";
  import KeyCombo from "@/components/KeyCombo.svelte";
  import {
    Button,
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
  } from "@/design-system";
  import type { EnvironmentInfo } from "@/lib/ipc";
  import { sortBySaved } from "@/lib/ordering";
  import { router } from "@/navigation/router.svelte";
  import { openProject, useEnvironmentStatus, useEnvironments, useProjects } from "@/stores/context.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";

  let { onsearch }: { onsearch: () => void } = $props();

  const environments = useEnvironments();
  const status = useEnvironmentStatus();
  const projects = useProjects();

  const active = $derived(environments.data?.find((env) => env.id === session.environment));
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  // In the order chosen on the Projects page, when there is one.
  const orderedProjects = $derived(sortBySaved(projects.data ?? [], (item) => item.id, preferences.projectOrder[session.environment] ?? []));
  const searchCombo = $derived(preferences.bindings.find((binding) => binding.action.id === "search")?.combo ?? null);

  // Fall back to the host when the remembered environment no longer exists.
  $effect(() => {
    const list = environments.data;
    if (list && list.length > 0 && !list.some((env) => env.id === session.environment)) {
      session.setEnvironment(list[0]!.id);
    }
  });

  /** Switching re-targets every page, so unsaved text is asked about first. */
  async function switchTo(current: string | null, next: string | null, change: () => void) {
    if (current !== next && (await drafts.confirmLeave())) change();
  }

  function describe(env: EnvironmentInfo): string {
    if (!env.available) return env.unavailableReason ?? "Not available";
    if (env.wsl) return `WSL ${env.wsl.version} · ${env.wsl.state}`;
    return "This computer";
  }
</script>

<header class="border-line-subtle flex h-[var(--layout-titlebar-h)] shrink-0 items-center gap-2 border-b px-4">
  <DropdownMenu>
    <DropdownMenuTrigger>
      {#snippet child({ props })}
        <Button {...props} variant="ghost" class="h-8 gap-2 px-2">
          <span class="sr-only">Environment:</span>
          {#if active?.wsl}<Terminal class="text-scope-local" />{:else}<Monitor class="text-fg-subtle" />{/if}
          <span class="font-medium">{active?.label ?? "…"}</span>
          {#if status.data?.activeVersion}
            <span class="text-fg-subtle font-mono text-xs tabular-nums">{status.data.activeVersion}</span>
          {:else if status.isPending}
            <span class="text-fg-subtle text-xs">checking…</span>
          {:else if status.data}
            <span class="text-warning-fg text-xs">Claude Code not found</span>
          {/if}
          <ChevronsUpDown class="text-fg-subtle size-3.5" />
        </Button>
      {/snippet}
    </DropdownMenuTrigger>
    <DropdownMenuContent align="start" class="w-72">
      <DropdownMenuGroup>
        <DropdownMenuLabel>Environment</DropdownMenuLabel>
        {#each environments.data ?? [] as env (env.id)}
          <DropdownMenuItem disabled={!env.available} onSelect={() => void switchTo(session.environment, env.id, () => session.setEnvironment(env.id))}>
            {#if env.wsl}<Terminal />{:else}<Monitor />{/if}
            <div class="min-w-0 flex-1">
              <div class="truncate">{env.label}</div>
              <div class="text-fg-subtle truncate text-xs">{describe(env)}</div>
            </div>
            {#if env.id === session.environment}<Check class="text-brand-fg" />{/if}
          </DropdownMenuItem>
        {/each}
      </DropdownMenuGroup>
      <DropdownMenuSeparator />
      <DropdownMenuItem onSelect={() => router.navigate("environments")}>Manage environments…</DropdownMenuItem>
    </DropdownMenuContent>
  </DropdownMenu>

  <span class="text-line-strong select-none" aria-hidden="true">/</span>

  <DropdownMenu>
    <DropdownMenuTrigger>
      {#snippet child({ props })}
        <Button {...props} variant="ghost" class="h-8 max-w-64 min-w-0 shrink gap-2 px-2">
          <span class="sr-only">Project:</span>
          <Folder class={project ? "text-scope-project" : "text-fg-subtle"} />
          <span class={project ? "truncate font-medium" : "text-fg-muted truncate"}>{project?.name ?? "No project"}</span>
          <ChevronsUpDown class="text-fg-subtle size-3.5" />
        </Button>
      {/snippet}
    </DropdownMenuTrigger>
    <DropdownMenuContent align="start" class="w-80">
      <DropdownMenuGroup>
        <DropdownMenuLabel>Project</DropdownMenuLabel>
        <DropdownMenuItem onSelect={() => void switchTo(session.projectId, null, () => session.setProject(null))}>
          <div class="min-w-0 flex-1">
            <div>No project</div>
            <div class="text-fg-subtle text-xs">Only your user-level configuration</div>
          </div>
          {#if !project}<Check class="text-brand-fg" />{/if}
        </DropdownMenuItem>
        {#each orderedProjects as item (item.id)}
          <DropdownMenuItem disabled={!item.exists} onSelect={() => void switchTo(session.projectId, item.id, () => openProject(item.id))}>
            <Folder />
            <div class="min-w-0 flex-1">
              <div class="truncate">{item.name}</div>
              <div class="text-fg-subtle truncate font-mono text-xs" title={item.path}>{item.exists ? item.path : `Folder not found: ${item.path}`}</div>
            </div>
            {#if item.id === session.projectId}<Check class="text-brand-fg" />{/if}
          </DropdownMenuItem>
        {/each}
      </DropdownMenuGroup>
      <DropdownMenuSeparator />
      <DropdownMenuItem onSelect={() => router.navigate("projects")}>Add or manage projects…</DropdownMenuItem>
    </DropdownMenuContent>
  </DropdownMenu>

  <div class="flex-1"></div>

  <button
    type="button"
    onclick={onsearch}
    title="Search settings and actions"
    class="bg-sunken text-fg-muted hover:text-fg rounded-control border-line-subtle flex h-8 w-72 min-w-24 items-center gap-2 border px-2.5 whitespace-nowrap transition-colors"
  >
    <Search class="size-3.5" />
    <span class="flex-1 truncate text-left">Search settings and actions</span>
    {#if searchCombo}<KeyCombo combo={searchCombo} />{/if}
  </button>
</header>
