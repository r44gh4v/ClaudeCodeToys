<script lang="ts">
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import { toast } from "svelte-sonner";
  import KeyCombo from "@/components/KeyCombo.svelte";
  import { Button } from "@/design-system";
  import { comboText } from "@/lib/keys";
  import type { Binding } from "@/navigation/shortcuts";
  import { platform } from "@/stores/platform.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import ShortcutDialog from "./ShortcutDialog.svelte";
  import { bindingNote } from "./model";

  let editing = $state<Binding | null>(null);
  const changed = $derived(Object.keys(preferences.shortcuts).length > 0);
  const groups = $derived([
    { title: "Actions", bindings: preferences.bindings.filter((binding) => binding.action.page === undefined) },
    { title: "Go to a page", bindings: preferences.bindings.filter((binding) => binding.action.page !== undefined) },
  ]);
  const command = $derived(platform.os === "macos" ? "⌘" : "Ctrl");

  function resetAll() {
    const before = $state.snapshot(preferences.shortcuts);
    preferences.resetShortcuts();
    toast.success("Every shortcut is back to its default", {
      action: { label: "Undo", onClick: () => void preferences.applyEntries([{ key: "shortcuts", value: before }]) },
    });
  }

  function reset(binding: Binding) {
    preferences.setShortcut(binding.action.id, undefined);
    const { id, title, defaultCombo } = binding.action;
    // Another action may have been given the default in the meantime: then there is nothing to go back to.
    const after = preferences.bindings.find((candidate) => candidate.action.id === id);
    if (after?.state === "displaced" && after.clash) {
      const holder = after.heldBy?.title ?? "another action";
      toast.warning(`“${title}” has no shortcut: its default, ${comboText(after.clash.combo, platform.os)}, is used by “${holder}”`);
      return;
    }
    toast.success(defaultCombo ? `“${title}” is back to ${comboText(defaultCombo, platform.os)}` : `“${title}” has no shortcut again`);
  }
</script>

<div class="flex flex-col gap-3">
  <div class="flex items-start gap-3">
    <p class="text-fg-muted min-w-0 flex-1 text-xs">Shortcuts work anywhere in the app. While you type in a box, only the ones with {command} work, so typing is never taken over.</p>
    {#if changed}
      <Button variant="outline" size="sm" onclick={resetAll}><RotateCcw /> Reset all</Button>
    {/if}
  </div>
  {#each groups as group (group.title)}
    <div class="-mx-row-x">
      <h3 class="text-fg-subtle px-row-x -mb-1.5 pt-2 text-xs font-medium">{group.title}</h3>
      <div data-rows>
        {#each group.bindings as binding (binding.action.id)}
          {const note = $derived(bindingNote(binding, platform.os))}
          <!-- One line per action, its keys centred on it, like the sidebar and Overview lists. -->
          <div class="px-row-x flex min-h-14 items-center gap-3 py-2" data-action={binding.action.id}>
            <div class="min-w-0 flex-1">
              <div class="text-fg font-medium">{binding.action.title}</div>
              {#if note}<p class="text-fg-muted mt-0.5 text-xs">{note}</p>{/if}
            </div>
            <div class="flex shrink-0 items-center gap-2">
              {#if binding.combo}
                <KeyCombo combo={binding.combo} />
              {:else}
                <span class="text-fg-subtle text-xs">None</span>
              {/if}
              <Button
                variant="outline"
                size="sm"
                aria-label={binding.combo ? `Change the shortcut for ${binding.action.title}` : `Set a shortcut for ${binding.action.title}`}
                onclick={() => (editing = binding)}
              >
                {binding.combo ? "Change" : "Set"}
              </Button>
              {#if binding.state === "custom" || binding.state === "off" || binding.state === "refused" || binding.clash?.chosen}
                <Button
                  variant="ghost"
                  size="icon-sm"
                  aria-label={`Reset the shortcut for ${binding.action.title}`}
                  title="Back to the default"
                  onclick={() => reset(binding)}
                >
                  <RotateCcw />
                </Button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/each}
</div>

<ShortcutDialog binding={editing} onclose={() => (editing = null)} />
