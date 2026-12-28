<script lang="ts">
  import { type Component, onMount } from "svelte";
  import { toast } from "svelte-sonner";
  import { ErrorState } from "@/design-system";
  import { comboOf, isTypingTarget, worksWhileTyping } from "@/lib/keys";
  import { unreadableMessage } from "@/lib/preferences";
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
      // Said once, when the app starts. The Preferences page repeats it where the defaults are shown.
      if (unreadable.length > 0) toast.warning("Some preferences could not be read", { description: unreadableMessage(unreadable) });
    });
  });

  const commands: Record<CommandId, () => void> = {
    search: () => (paletteOpen = !paletteOpen),
    "theme.mode": () => appearance.update({ mode: appearance.resolvedMode === "dark" ? "light" : "dark" }),
  };

  function run(action: ShortcutAction) {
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
   * with the list inside it, and no longer counts.
   */
  function overlayOpen(): boolean {
    return Array.from(document.querySelectorAll(OVERLAYS)).some((overlay) => overlay.closest('[data-state="closed"]') === null);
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

  const isWsl = $derived(session.environment.startsWith("wsl:"));
</script>

<svelte:window {onkeydown} />

<a
  href="#main"
  onclick={skipToContent}
  class="bg-brand text-on-brand rounded-control sr-only z-50 px-3 py-2 focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
>
  Skip to content
</a>

<div class="bg-app text-fg flex h-dvh w-full overflow-hidden">
  <Sidebar />
  <div class="flex min-w-0 flex-1 flex-col">
    <!-- A coloured edge marks a non-host environment, so edits never land in the wrong place unnoticed. -->
    <div class={isWsl ? "bg-scope-local h-0.5 shrink-0" : "h-0.5 shrink-0"} aria-hidden="true"></div>
    <TopBar onsearch={() => (paletteOpen = true)} />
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

<CommandPalette bind:open={paletteOpen} />
<ReviewDialog />
<RunDialog />
<DraftDialog />
<Welcome />
