<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Folder from "@lucide/svelte/icons/folder";
  import Menu from "@lucide/svelte/icons/menu";
  import Monitor from "@lucide/svelte/icons/monitor";
  import Search from "@lucide/svelte/icons/search";
  import Terminal from "@lucide/svelte/icons/terminal";
  import KeyCombo from "@/components/KeyCombo.svelte";
  import Mark from "@/components/Mark.svelte";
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
  import { cn } from "@/lib/cn";
  import type { EnvironmentInfo } from "@/lib/ipc";
  import { sortBySaved } from "@/lib/ordering";
  import { router } from "@/navigation/router.svelte";
  import { openProject, useEnvironmentStatus, useEnvironments, useProjects } from "@/stores/context.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";

  interface Props {
    onsearch: () => void;
    /** Opens the pages as a drawer. Given when the window is too narrow for the sidebar. */
    onmenu?: () => void;
    menuOpen?: boolean;
  }

  let { onsearch, onmenu, menuOpen = false }: Props = $props();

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
    const where = env.wsl ? `WSL ${env.wsl.version} · ${env.wsl.state}` : "This computer";
    // The version is told here and on Overview, not in the title bar.
    const version = env.id === session.environment ? status.data?.activeVersion : null;
    return version ? `${where} · Claude Code ${version}` : where;
  }
</script>

<header class="bg-titlebar h-titlebar pr-frame flex shrink-0 items-center">
  {#if onmenu}
    <div class="pl-frame flex shrink-0 items-center gap-2.5 pr-2">
      <Button variant="ghost" size="icon" class="size-control-sm" aria-label="Menu" aria-haspopup="dialog" aria-expanded={menuOpen} onclick={onmenu}>
        <Menu class="size-4.5" />
      </Button>
      <a href={router.href("")} class="rounded-xs flex">
        <Mark />
        <span class="sr-only">ClaudeCodeToys</span>
      </a>
    </div>
  {:else}
    <!-- As wide as the sidebar below it, so that the two switchers start where the page does. -->
    <div class="w-sidebar flex shrink-0 items-center pl-5.5">
      <a href={router.href("")} class="text-fg rounded-xs flex items-center gap-2.5 font-semibold tracking-(--tracking-display) whitespace-nowrap">
        <Mark />
        ClaudeCodeToys
      </a>
    </div>
  {/if}

  <div class="flex min-w-0 items-center gap-0.5">
    <DropdownMenu>
      <DropdownMenuTrigger>
        {#snippet child({ props })}
          <!-- A Linux environment takes its own colour and an edge, so a change never lands in the wrong place unnoticed. -->
          <Button
            {...props}
            variant="ghost"
            class={cn("h-control min-w-0 shrink gap-2 px-2.25 font-normal", active?.wsl ? "text-scope-local border-scope-local hover:text-scope-local font-semibold" : "text-fg-muted")}
          >
            <span class="sr-only">Environment:</span>
            {#if active?.wsl}<Terminal class="text-scope-local size-4.25" />{:else}<Monitor class="text-fg-subtle size-4.25" />{/if}
            <span class="truncate">{active?.label ?? "…"}</span>
            {#if status.isPending}
              <span class="text-fg-subtle text-xs">checking…</span>
            {:else if status.data && !status.data.activeVersion}
              <span class="text-warning-fg text-xs font-medium">Claude Code not found</span>
            {/if}
            <ChevronDown class="text-fg-subtle size-3.5 opacity-70" />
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
                <div class="text-fg-subtle truncate text-caption">{describe(env)}</div>
              </div>
              {#if env.id === session.environment}<Check class="text-brand-fg" />{/if}
            </DropdownMenuItem>
          {/each}
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => router.navigate("environments")}>Manage environments…</DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>

    <span class="text-fg-disabled px-0.5 select-none" aria-hidden="true">/</span>

    <DropdownMenu>
      <DropdownMenuTrigger>
        {#snippet child({ props })}
          <Button {...props} variant="ghost" class="h-control max-w-64 min-w-0 shrink gap-2 px-2.25 font-normal">
            <span class="sr-only">Project:</span>
            <Folder class="text-fg-subtle size-4.25" />
            <span class={cn("truncate", project ? "text-fg" : "text-fg-muted")}>{project?.name ?? "No project"}</span>
            <ChevronDown class="text-fg-subtle size-3.5 opacity-70" />
          </Button>
        {/snippet}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" class="w-80">
        <DropdownMenuGroup>
          <DropdownMenuLabel>Project</DropdownMenuLabel>
          <DropdownMenuItem onSelect={() => void switchTo(session.projectId, null, () => session.setProject(null))}>
            <!-- The room the projects' folders take, so that every name starts on one line. -->
            <span class="size-4 shrink-0" aria-hidden="true"></span>
            <div class="min-w-0 flex-1">
              <div>No project</div>
              <div class="text-fg-subtle text-caption">Only your user-level configuration</div>
            </div>
            {#if !project}<Check class="text-brand-fg" />{/if}
          </DropdownMenuItem>
          {#each orderedProjects as item (item.id)}
            <DropdownMenuItem disabled={!item.exists} onSelect={() => void switchTo(session.projectId, item.id, () => openProject(item.id))}>
              <Folder />
              <div class="min-w-0 flex-1">
                <div class="truncate">{item.name}</div>
                <div class="text-fg-subtle truncate font-mono text-caption" title={item.path}>{item.exists ? item.path : `Folder not found: ${item.path}`}</div>
              </div>
              {#if item.id === session.projectId}<Check class="text-brand-fg" />{/if}
            </DropdownMenuItem>
          {/each}
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => router.navigate("projects")}>Add or manage projects…</DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  </div>

  <div class="min-w-3 flex-1"></div>

  <button
    type="button"
    onclick={onsearch}
    class={cn(
      "border-control-line bg-control text-fg-subtle shadow-control rounded-control hover:bg-control-hover hover:text-fg-muted h-control flex shrink-0 items-center gap-2.5 border pr-1.75 pl-3 whitespace-nowrap transition-colors",
      !onmenu && "w-68 max-[1180px]:w-55",
    )}
  >
    <Search class="size-4" />
    <span class="flex-1 text-left">Search</span>
    {#if searchCombo}<KeyCombo combo={searchCombo} class="max-[560px]:hidden" />{/if}
  </button>
</header>
