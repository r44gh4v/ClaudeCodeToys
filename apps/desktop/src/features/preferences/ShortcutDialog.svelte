<script lang="ts">
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Input, Label } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { Binding } from "@/navigation/shortcuts";
  import { platform } from "@/stores/platform.svelte";
  import { preferences } from "@/stores/preferences.svelte";
  import { type Recording, recordPress, startRecording } from "./model";

  /**
   * Records a new combination for one action. Every key pressed in the box
   * is taken as part of the shortcut, except Tab (move on), Escape (close)
   * and Enter (save). While the dialog is open no shortcut runs.
   */
  let { binding, onclose }: { binding: Binding | null; onclose: () => void } = $props();

  let recording = $state<Recording | null>(null);
  /** The last whole result, shown again when held modifiers are let go. */
  let settled = $state<Recording | null>(null);

  $effect(() => {
    const target = binding;
    preferences.recording = target !== null;
    if (target) {
      // A local first: reading `recording` here would make this effect run on every key.
      const start = startRecording(target, platform.os);
      recording = start;
      settled = start;
    }
    return () => {
      preferences.recording = false;
    };
  });

  function onkeydown(event: KeyboardEvent) {
    if (!binding) return;
    const next = recordPress(event, platform.os, preferences.bindings, binding.action.id);
    if (!next) return;
    event.preventDefault();
    event.stopPropagation();
    recording = next;
    if (!next.partial) settled = next;
  }

  /** Keys that were held and let go without another, or left behind with the box, change nothing. */
  const letGo = () => {
    if (recording?.partial) recording = settled;
  };

  function onkeyup(event: KeyboardEvent) {
    if (!event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey) letGo();
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    if (!binding || !settled?.candidate) return;
    preferences.setShortcut(binding.action.id, settled.candidate);
    onclose();
  }

  function turnOff() {
    if (!binding) return;
    preferences.setShortcut(binding.action.id, null);
    onclose();
  }

  const tones = { neutral: "text-fg-muted", success: "text-success-fg", danger: "text-danger-fg" } as const;
</script>

<Dialog open={binding !== null} onOpenChange={(open) => !open && onclose()}>
  <DialogContent class="sm:max-w-md">
    {#if binding}
      <form class="flex flex-col gap-4" onsubmit={save}>
        <DialogHeader>
          <DialogTitle>Shortcut for “{binding.action.title}”</DialogTitle>
          <DialogDescription>
            Press the keys you want to use while this box has the focus, then save. Tab moves on and Esc closes without changing anything.
          </DialogDescription>
        </DialogHeader>
        <div class="flex flex-col gap-1.5">
          <Label for="shortcut-keys">New shortcut</Label>
          <Input
            id="shortcut-keys"
            readonly
            autocomplete="off"
            value={recording?.display ?? ""}
            placeholder="Press keys"
            aria-describedby="shortcut-status"
            class="font-mono"
            {onkeydown}
            {onkeyup}
            onblur={letGo}
          />
          <p id="shortcut-status" role="status" class={cn("min-h-10 text-xs", tones[recording?.tone ?? "neutral"])}>{recording?.message ?? ""}</p>
        </div>
        <DialogFooter class="sm:justify-between">
          <div>
            {#if binding.combo}
              <Button type="button" variant="ghost" onclick={turnOff}>Turn off</Button>
            {/if}
          </div>
          <div class="flex gap-2">
            <Button type="button" variant="outline" onclick={onclose}>Cancel</Button>
            <!-- From the last whole combination: Shift held on the way back to this button must not turn it off. -->
            <Button type="submit" disabled={!settled?.candidate}>Save</Button>
          </div>
        </DialogFooter>
      </form>
    {/if}
  </DialogContent>
</Dialog>
