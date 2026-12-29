<script lang="ts">
  import { type Component, onMount, tick } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import { toast } from "svelte-sonner";
  import { Dialog, DialogContent, DialogDescription, DialogTitle, ErrorState } from "@/design-system";
  import { comboOf, isTypingTarget, worksWhileTyping } from "@/lib/keys";
  import { unreadableMessage } from "@/lib/preferences";
  import { cn } from "@/lib/cn";
  import { findPage } from "@/navigation/pages";
  import { router } from "@/navigation/router.svelte";
  import { type CommandId, type ShortcutAction, actionFor } from "@/navigation/shortcuts";
  import { platform } from "@/stores/platform.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { session } from "@/stores/session.svelte";
  import { appearance } from "@/themes/appearance.svelte";
  import { guardWindowClose, isReloadKey, reportUnsaved } from "@/lib/native";
  import { drafts } from "@/stores/drafts.svelte";
  import CommandPalette from "./CommandPalette.svelte";
  import DraftDialog from "./DraftDialog.svelte";
  import DatabaseNotice from "./DatabaseNotice.svelte";
  import ReviewDialog from "./ReviewDialog.svelte";
  import RunDialog from "./RunDialog.svelte";
  import Sidebar from "./Sidebar.svelte";
  import TopBar from "./TopBar.svelte";
  import Welcome from "./Welcome.svelte";

  let paletteOpen = $state(false);

  const page = $derived(findPage(router.location.path));

  // Too narrow for a sidebar beside the page: it becomes a drawer behind a menu button.
  const narrow = new MediaQuery("max-width: 999px");
  let drawerOpen = $state(false);
  // Choosing a page, however it was chosen, and widening the window both close it.
  $effect(() => {
    void router.location.path;
    void narrow.current;
    drawerOpen = false;
  });
  let drawer = $state<HTMLElement | null>(null);
  function focusOpenPage(): boolean {
    const current = drawer?.querySelector<HTMLElement>('[aria-current="page"]');
    current?.focus();
    return Boolean(current);
  }
  // Opened before the saved layout was read, the drawer had no entry yet and holds the focus itself.
  $effect(() => {
    if (!drawerOpen || !preferences.loaded) return;
    void tick().then(() => {
      if (drawer && document.activeElement === drawer) focusOpenPage();
    });
  });

  // Pages load on demand, so a feature costs nothing until it is opened.
  let loaded = $state<{ path: string; component: Component } | null>(null);
  let loadError = $state<string | null>(null);

  $effect(() => {
    const target = page;
    if (!target) return;
    loadError = null;
    let cancelled = false;
    target
      .load()
      .then((module) => {
        if (!cancelled) loaded = { path: target.path, component: module.default };
      })
      .catch((error: unknown) => {
        if (!cancelled) loadError = error instanceof Error ? error.message : String(error);
      });
    return () => {
      cancelled = true;
    };
  });

  router.blocker = { blocks: () => drafts.unsaved().length > 0, confirm: () => drafts.confirmLeave() };
  onMount(() => guardWindowClose(() => drafts.unsaved().length > 0, () => drafts.confirmLeave()));
  const unsaved = $derived(drafts.unsaved().length > 0);
  $effect(() => reportUnsaved(unsaved));

  // The link stays a link for assistive technology, but must not change the
  // address: the router reads the part after "#" as the page to show.
  function skipToContent(event: MouseEvent) {
    event.preventDefault();
    document.getElementById("main")?.focus();
  }

  onMount(() => {
    void platform.restore();
    void preferences.restore().then((unreadable) => {
      // Said once, when the app starts. The Settings page repeats it where the defaults are shown.
      if (unreadable.length > 0) toast.warning("Some preferences could not be read", { description: unreadableMessage(unreadable) });
    });
  });

  const commands: Record<CommandId, () => void> = {
    search: () => (paletteOpen = !paletteOpen),
    "theme.mode": () => appearance.update({ mode: appearance.resolvedMode === "dark" ? "light" : "dark" }),
  };

  function run(action: ShortcutAction) {
    drawerOpen = false;
    if (action.page !== undefined) {
      paletteOpen = false;
      router.navigate(action.page);
    } else if (action.command) {
      commands[action.command]();
    }
  }

  const OVERLAYS = ["dialog", "alertdialog", "menu", "listbox"].map((role) => `[role="${role}"]`).join(", ");

  /**
   * A dialog, menu or list other than search is open: shortcuts would act
   * behind it. One that is closing stays in the page while it fades out,
   * with the list inside it, and no longer counts. Nor does the drawer of
   * pages, which a shortcut closes.
   */
  function overlayOpen(): boolean {
    return Array.from(document.querySelectorAll(OVERLAYS)).some((overlay) => overlay.closest('[data-state="closed"], [data-drawer]') === null);
  }

  // Shortcuts from the registry, with the user's changes. A key that a
  // field or a menu already handled is left alone, and in a text box only a
  // shortcut with the command key runs, so typing is never taken over.
  function onkeydown(event: KeyboardEvent) {
    // A reload key held back for unsaved text was not handled by anything, so a
    // shortcut bound to it still runs.
    const handled = event.defaultPrevented && !isReloadKey(event);
    if (handled || event.isComposing || preferences.recording) return;
    const combo = comboOf(event, platform.os);
    const action = combo ? actionFor(preferences.bindings, combo) : undefined;
    if (!combo || !action) return;
    if (isTypingTarget(event.target) && !worksWhileTyping(combo)) return;
    if (!paletteOpen && overlayOpen()) return;
    event.preventDefault();
    if (!event.repeat) run(action);
  }
</script>

<svelte:window {onkeydown} />

<a
  href="#main"
  onclick={skipToContent}
  class="bg-brand text-on-brand rounded-control sr-only z-50 px-3 py-2 focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
>
  Skip to content
</a>

<div class="bg-app text-fg flex h-dvh w-full flex-col overflow-hidden max-[1180px]:[--layout-sidebar-w:var(--layout-sidebar-w-narrow)]">
  <TopBar onsearch={() => (paletteOpen = true)} onmenu={narrow.current ? () => (drawerOpen = true) : undefined} menuOpen={drawerOpen} />
  <div class="flex min-h-0 flex-1">
    {#if !narrow.current}<Sidebar />{/if}
    <!-- The page is a sheet on the frame. Its edge is a shadow; with system colours, which drop shadows, a line. -->
    <div class={cn("bg-sheet rounded-sheet shadow-raised mr-frame mb-frame forced-colors:border-line flex min-w-0 flex-1 flex-col overflow-hidden forced-colors:border", narrow.current && "ml-frame")}>
      <DatabaseNotice />
      <main id="main" tabindex="-1" class="min-h-0 flex-1 outline-none">
        {#if !page}
          <div class="p-8">
            <ErrorState message="That page does not exist." />
          </div>
        {:else if loadError}
          <div class="p-8">
            <ErrorState message="This page could not be loaded." detail={loadError} />
          </div>
        {:else if loaded && loaded.path === page.path}
          {const PageComponent = $derived(loaded.component)}
          {#key `${session.environment}:${page.path}`}
            <PageComponent />
          {/key}
        {/if}
      </main>
    </div>
  </div>
</div>

{#if narrow.current}
  <!-- A dialog, so that focus stays inside and Escape closes it. -->
  <Dialog bind:open={drawerOpen}>
    <!-- Its own slot name: the drawer is a panel of the frame, not a box in the middle of the window. -->
    <DialogContent
      bind:ref={drawer}
      data-slot="drawer"
      data-drawer
      showCloseButton={false}
      class="bg-sidebar shadow-modal data-open:slide-in-from-left data-closed:slide-out-to-left data-open:zoom-in-100 data-closed:zoom-out-100 rounded-r-sheet forced-colors:border-line top-0 left-0 flex h-dvh w-66 max-w-[calc(100%-3rem)] translate-x-0 translate-y-0 flex-col gap-0 rounded-l-none p-0 pt-3 ring-0 sm:max-w-[calc(100%-3rem)] forced-colors:border-r"
      onOpenAutoFocus={(event) => {
        if (focusOpenPage()) event.preventDefault();
      }}
    >
      <DialogTitle class="sr-only">Menu</DialogTitle>
      <DialogDescription class="sr-only">The pages of ClaudeCodeToys</DialogDescription>
      <Sidebar class="w-full flex-1" onnavigate={() => (drawerOpen = false)} />
    </DialogContent>
  </Dialog>
{/if}

<CommandPalette bind:open={paletteOpen} />
<ReviewDialog />
<RunDialog />
<DraftDialog />
<Welcome />
