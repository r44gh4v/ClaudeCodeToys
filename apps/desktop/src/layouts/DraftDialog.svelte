<!-- Asks before unsaved text is thrown away. Rendered once in the shell; driven by the `drafts` store. -->
<script lang="ts">
  import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
  } from "@/design-system";
  import { drafts } from "@/stores/drafts.svelte";

  const labels = $derived(drafts.pending?.labels ?? []);
</script>

<!-- Mounted only while asking: that puts it above a form dialog that was opened earlier. -->
{#if drafts.pending}
<AlertDialog open onOpenChange={(open) => !open && drafts.settle(false)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Discard unsaved changes?</AlertDialogTitle>
      <AlertDialogDescription>
        You have not saved {labels.join(", ")}. If you continue, what you typed is lost.
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep editing</AlertDialogCancel>
      <AlertDialogAction onclick={() => drafts.settle(true)}>Discard changes</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
{/if}
