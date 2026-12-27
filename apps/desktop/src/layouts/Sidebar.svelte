<script lang="ts">
  import { cn } from "@/lib/cn";
  import { mergeOrder } from "@/lib/ordering";
  import { type PageGroup, alwaysInSidebar, groupTitles, pageId, pages } from "@/navigation/pages";
  import { router } from "@/navigation/router.svelte";
  import { Switch } from "@/design-system";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";

  const groups: PageGroup[] = ["overview", "configure", "extend", "workspace", "insight"];

  // The pages in the order chosen on the Preferences page, without the ones
  // hidden there. A hidden page is still reached through search.
  const shown = $derived.by(() => {
    const hidden = new Set(preferences.sidebar.hidden.filter((id) => !alwaysInSidebar.has(id)));
    return mergeOrder(pages.map(pageId), preferences.sidebar.order)
      .filter((id) => !hidden.has(id))
      .flatMap((id) => pages.find((page) => pageId(page) === id) ?? []);
  });
  const footer = $derived(shown.filter((page) => page.group === "app"));
</script>

<nav aria-label="Main" class="bg-sidebar border-line-subtle flex w-[var(--layout-sidebar-w)] shrink-0 flex-col border-r">
  <a href={router.href("")} class="flex h-[calc(var(--layout-titlebar-h)+2px)] shrink-0 items-center gap-2.5 px-4">
    <!-- The mark: a toolbox with a prompt cursor. -->
    <svg viewBox="0 0 24 24" class="size-6 shrink-0" aria-hidden="true">
      <rect x="1" y="1" width="22" height="22" rx="6" class="fill-brand" />
      <path d="M9.5 8.5V7.6a1.6 1.6 0 0 1 1.6-1.6h1.8a1.6 1.6 0 0 1 1.6 1.6v.9" fill="none" class="stroke-on-brand" stroke-width="1.4" stroke-linecap="round" />
      <rect x="5.5" y="8.5" width="13" height="9.5" rx="2" class="fill-on-brand" />
      <path d="m8.6 12 1.7 1.5-1.7 1.5" fill="none" class="stroke-brand" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      <rect x="11.6" y="14.4" width="3.6" height="1.3" rx=".65" class="fill-warning" />
    </svg>
    <span class="font-display text-fg text-[0.9375rem] font-semibold tracking-tight">ClaudeCodeToys</span>
  </a>

  <div class="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3">
    <!-- Drawn once the saved layout is known, so the pages do not jump about on start. -->
    {#each preferences.loaded ? groups : [] as group (group)}
      {const items = $derived(shown.filter((page) => page.group === group))}
      {#if items.length > 0}
        <div class="mt-3 first:mt-1">
          {#if groupTitles[group]}
            <div class="text-fg-subtle px-2.5 pb-1 text-xs font-medium tracking-wide uppercase">{groupTitles[group]}</div>
          {/if}
          <ul class="flex flex-col gap-px">
            {#each items as page (page.path)}
              {const current = $derived(router.location.path === page.path)}
              <li>
                <a
                  href={router.href(page.path)}
                  aria-current={current ? "page" : undefined}
                  class={cn(
                    "rounded-control flex h-8 items-center gap-2.5 px-2.5 transition-colors",
                    current ? "bg-selected text-fg font-medium" : "text-fg-muted hover:bg-hover hover:text-fg",
                  )}
                >
                  <page.icon class={cn("size-4 shrink-0", current ? "text-brand-fg" : "text-fg-subtle")} />
                  <span class="truncate">{page.title}</span>
                </a>
              </li>
            {/each}
          </ul>
        </div>
      {/if}
    {/each}
  </div>

  <div class="border-line-subtle flex shrink-0 flex-col gap-1 border-t p-2.5">
    <label class="text-fg-muted hover:bg-hover rounded-control flex h-8 items-center gap-2.5 px-2.5">
      <span class="flex-1">Show advanced</span>
      <Switch size="sm" checked={session.advanced} onCheckedChange={(checked) => session.setAdvanced(checked)} />
    </label>
    {#each preferences.loaded ? footer : [] as page (page.path)}
      {const current = $derived(router.location.path === page.path)}
      <a
        href={router.href(page.path)}
        aria-current={current ? "page" : undefined}
        class={cn(
          "rounded-control flex h-8 items-center gap-2.5 px-2.5 transition-colors",
          current ? "bg-selected text-fg font-medium" : "text-fg-muted hover:bg-hover hover:text-fg",
        )}
      >
        <page.icon class={cn("size-4 shrink-0", current ? "text-brand-fg" : "text-fg-subtle")} />
        <span class="truncate">{page.title}</span>
      </a>
    {/each}
  </div>
</nav>
