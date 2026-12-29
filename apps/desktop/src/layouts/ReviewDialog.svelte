<!--
  Shows what a change will do before it is saved: the file, the exact diff
  (secrets masked), anything that weakens protection, and anything that
  blocks saving. Rendered once in the shell; driven by the `changes` store.

  A change that loosens protection is titled as a question (the caller's
  `question`, or a general one); one that is high-risk also needs the box
  ticked. What to know is a dot and a line; only what stops the change is a
  filled notice.
-->
<script lang="ts">
  import { Button, Checkbox, CodeText, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DiffView, Label, Notice } from "@/design-system";
  import { returnFocus } from "@/lib/focus-return";
  import type { Severity } from "@/lib/ipc";
  import { cn } from "@/lib/cn";
  import { showHidden } from "@/lib/hidden";
  import { changes } from "@/stores/changes.svelte";

  const pending = $derived(changes.pending);
  const preview = $derived(pending?.preview);
  const blocked = $derived((preview?.problems.length ?? 0) > 0);
  const hasDanger = $derived(preview?.warnings.some((warning) => warning.severity === "danger") ?? false);

  const loosens = $derived(!blocked && (preview?.loosensProtection ?? false));
  const title = $derived(
    blocked ? "This change cannot be saved" : loosens ? (pending?.question ?? "Save this with less protection?") : (pending?.heading ?? "Review before saving"),
  );

  let acknowledged = $state(false);
  $effect(() => {
    // A new review starts unacknowledged.
    if (pending) acknowledged = false;
  });

  const dot: Record<Severity, string> = { info: "bg-fg-subtle", warning: "bg-warning", danger: "bg-danger" };
</script>

<Dialog
  open={pending !== null}
  onOpenChange={(open) => {
    if (!open) changes.settle(false);
  }}
>
  {#if pending && preview}
    <DialogContent class="flex max-h-[85vh] flex-col gap-4 sm:max-w-130" showCloseButton={false} onCloseAutoFocus={(event) => returnFocus(event, changes.busy)}>
      <DialogHeader class="gap-1.5">
        <DialogTitle>{title}</DialogTitle>
        <!-- Read out when the dialog opens, with what there is to know before saying yes. -->
        <DialogDescription class="flex flex-col gap-1.5 text-sm">
          {#if !blocked && pending.title}<span class="block">{pending.title}</span>{/if}
          {#each preview.warnings as warning (warning.code + warning.message)}
            <span class="text-fg flex items-start gap-2" data-severity={warning.severity}>
              <span class={cn("rounded-pill mt-[calc((var(--type-sm-line)-var(--spacing)*1.75)/2)] size-[calc(var(--spacing)*1.75)] shrink-0", dot[warning.severity])} aria-hidden="true" data-dot></span>
              <span class="min-w-0 wrap-anywhere"><CodeText text={showHidden(warning.message)} /></span>
            </span>
          {/each}
        </DialogDescription>
      </DialogHeader>

      <!-- In a short window, as at 200% zoom, the whole dialog scrolls instead of this part of it. -->
      <div class="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto [@media(max-height:32rem)]:flex-none [@media(max-height:32rem)]:overflow-visible">
        {#each preview.problems as problem (problem)}
          <Notice tone="danger" title="Nothing was saved">{problem}</Notice>
        {/each}
        <p class="text-fg-subtle text-caption font-mono break-all">
          {preview.file.path}{#if preview.createsFile}<span class="font-sans"> · this file will be created</span>{/if}
        </p>
        <DiffView diff={preview.diff} maxHeight="18rem" />
        {#if !blocked && !preview.createsFile}
          <p class="text-fg-muted mt-1 text-xs">A copy of the file is kept, so you can undo this.</p>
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
