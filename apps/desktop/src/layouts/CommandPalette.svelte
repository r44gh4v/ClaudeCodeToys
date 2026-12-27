<script lang="ts">
  import Moon from "@lucide/svelte/icons/moon";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import SlidersHorizontal from "@lucide/svelte/icons/sliders-horizontal";
  import SquareTerminal from "@lucide/svelte/icons/square-terminal";
  import Sun from "@lucide/svelte/icons/sun";
  import { toast } from "svelte-sonner";
  import KeyCombo from "@/components/KeyCombo.svelte";
  import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandShortcut } from "@/design-system";
  import { backend } from "@/lib/ipc";
  import { mergeOrder } from "@/lib/ordering";
  import { refreshAll, useCommand } from "@/lib/query";
  import { pageId, pages } from "@/navigation/pages";
  import { router } from "@/navigation/router.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";
  import { appearance } from "@/themes/appearance.svelte";

  let { open = $bindable(false) }: { open: boolean } = $props();

  // Pages in the sidebar's order. A page hidden from the sidebar is still here: search always reaches it.
  const orderedPages = $derived(
    mergeOrder(pages.map(pageId), preferences.sidebar.order).flatMap((id) => pages.find((page) => pageId(page) === id) ?? []),
  );
  const keys = $derived(new Map(preferences.bindings.map((binding) => [binding.action.id, binding.combo])));

  // The registry is only fetched once the palette has been opened.
  let everOpened = $state(false);
  $effect(() => {
    if (open) everOpened = true;
  });
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting", "cli-option"] }), {
    enabled: () => everOpened,
    staleTime: 5 * 60_000,
  });

  const settings = $derived((registry.data?.entries ?? []).filter((entry) => entry.kind === "setting" && (session.advanced || !entry.advanced)));
  const options = $derived(
    (registry.data?.entries ?? []).filter((entry) => entry.kind === "cli-option" && entry.commandPath.length === 0 && entry.name !== "--help"),
  );

  function go(path: string, query?: Record<string, string>) {
    open = false;
    router.navigate(path, query);
  }

  async function rediscover() {
    open = false;
    const running = toast.loading("Reading what your Claude Code version offers…");
    try {
      const view = await backend.call("registry_refresh", { environment: session.environment, refresh: true });
      await refreshAll();
      toast.success(`Found ${view.entries.length} options, settings and variables`, { id: running });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Discovery failed.", { id: running });
    }
  }
</script>

<CommandDialog bind:open title="Search" description="Search pages, settings, launch options and actions" class="sm:max-w-[40rem]">
  <CommandInput placeholder="Search pages, settings, flags and actions…" aria-controls="search-results" />
  <CommandList id="search-results" class="max-h-[min(60vh,28rem)]">
    <CommandEmpty>Nothing matches. Try the setting's key, such as "defaultMode".</CommandEmpty>

    <CommandGroup heading="Go to">
      {#each orderedPages as page (page.path)}
        {const combo = $derived(keys.get(`go.${pageId(page)}`))}
        <CommandItem value={`page ${page.title} ${page.keywords ?? ""}`} onSelect={() => go(page.path)}>
          <page.icon />
          <span>{page.title}</span>
          <span class="text-fg-muted truncate text-xs">{page.summary}</span>
          {#if combo}<CommandShortcut class="tracking-normal"><KeyCombo {combo} /></CommandShortcut>{/if}
        </CommandItem>
      {/each}
    </CommandGroup>

    <CommandGroup heading="Actions">
      {const modeCombo = $derived(keys.get("theme.mode"))}
      <CommandItem
        value="action switch light dark mode appearance"
        onSelect={() => {
          appearance.update({ mode: appearance.resolvedMode === "dark" ? "light" : "dark" });
          open = false;
        }}
      >
        {#if appearance.resolvedMode === "dark"}<Sun />{:else}<Moon />{/if}
        <span>Switch to {appearance.resolvedMode === "dark" ? "light" : "dark"} mode</span>
        {#if modeCombo}<CommandShortcut class="tracking-normal"><KeyCombo combo={modeCombo} /></CommandShortcut>{/if}
      </CommandItem>
      <CommandItem value="action rediscover refresh options flags settings registry" onSelect={rediscover}>
        <RefreshCw />
        <span>Rediscover options from the installed Claude Code</span>
      </CommandItem>
    </CommandGroup>

    {#if settings.length > 0}
      <CommandGroup heading="Settings">
        {#each settings as entry (entry.id)}
          <CommandItem value={`setting ${entry.name} ${entry.description}`} onSelect={() => go("settings", { key: entry.name })}>
            <SlidersHorizontal />
            <span class="font-mono text-xs">{entry.name}</span>
            <span class="text-fg-muted truncate text-xs">{entry.description}</span>
          </CommandItem>
        {/each}
      </CommandGroup>
    {/if}

    {#if options.length > 0}
      <CommandGroup heading="Launch options">
        {#each options as entry (entry.id)}
          <CommandItem value={`flag ${entry.name} ${entry.aliases.join(" ")} ${entry.description}`} onSelect={() => go("launch", { q: entry.name })}>
            <SquareTerminal />
            <span class="font-mono text-xs">{entry.name}</span>
            <span class="text-fg-muted truncate text-xs">{entry.description}</span>
          </CommandItem>
        {/each}
      </CommandGroup>
    {/if}
  </CommandList>
</CommandDialog>
