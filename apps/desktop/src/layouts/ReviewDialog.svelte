<!--
  Shows what a change will do before it is saved: the file, the exact diff
  (secrets masked), anything that weakens protection, and anything that
  blocks saving. Rendered once in the shell; driven by the `changes` store.
-->
<script lang="ts">
  import { Button, Checkbox, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DiffView, Label, Notice } from "@/design-system";
  import { returnFocus } from "@/lib/focus-return";
  import type { Severity } from "@/lib/ipc";
  import { showHidden } from "@/lib/hidden";
  import { changes } from "@/stores/changes.svelte";

  const pending = $derived(changes.pending);
  const preview = $derived(pending?.preview);
  const blocked = $derived((preview?.problems.length ?? 0) > 0);
  const hasDanger = $derived(preview?.warnings.some((warning) => warning.severity === "danger") ?? false);

  let acknowledged = $state(false);
  $effect(() => {
    // A new review starts unacknowledged.
    if (pending) acknowledged = false;
  });

  const tone: Record<Severity, "info" | "warning" | "danger"> = { info: "info", warning: "warning", danger: "danger" };
</script>

<Dialog
  open={pending !== null}
  onOpenChange={(open) => {
    if (!open) changes.settle(false);
  }}
>
  {#if pending && preview}
    <DialogContent class="flex max-h-[85vh] flex-col gap-4 sm:max-w-130" onCloseAutoFocus={(event) => returnFocus(event, changes.busy)}>
      <DialogHeader>
        <DialogTitle>{blocked ? "This change cannot be saved" : "Review before saving"}</DialogTitle>
        <DialogDescription>
          {#if !blocked}<span class="text-fg block">{pending.title}</span>{/if}
          <span class="text-fg-subtle font-mono text-caption break-all">{preview.file.path}</span>
          {#if preview.createsFile}<span> · this file will be created</span>{/if}
        </DialogDescription>
      </DialogHeader>

      <!-- In a short window, as at 200% zoom, the whole dialog scrolls instead of this part of it. -->
      <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto [@media(max-height:32rem)]:flex-none [@media(max-height:32rem)]:overflow-visible">
        {#each preview.problems as problem (problem)}
          <Notice tone="danger" title="Nothing was saved">{problem}</Notice>
        {/each}
        {#each preview.warnings as warning (warning.code + warning.message)}
          <Notice tone={tone[warning.severity]}>{showHidden(warning.message)}</Notice>
        {/each}
        <DiffView diff={preview.diff} maxHeight="18rem" />
        {#if !blocked && !preview.createsFile}
          <p class="text-fg-muted text-xs">A copy of the file is kept, so you can undo this.</p>
        {/if}
      </div>

      {#if hasDanger && !blocked}
        <div class="flex items-start gap-2.5">
          <Checkbox id="review-acknowledge" bind:checked={acknowledged} class="mt-0.5" />
          <Label for="review-acknowledge" class="leading-snug font-normal">I understand this reduces protection and want to save it anyway.</Label>
        </div>
      {/if}

      <DialogFooter>
        <Button variant="outline" onclick={() => changes.settle(false)}>{blocked ? "Close" : "Cancel"}</Button>
        {#if !blocked}
          <!-- The notice and the box above carry the warning; a risky save is not a removal. -->
          <Button disabled={hasDanger && !acknowledged} onclick={() => changes.settle(true)}>
            {pending.confirmLabel}
          </Button>
        {/if}
      </DialogFooter>
    </DialogContent>
  {/if}
</Dialog>
