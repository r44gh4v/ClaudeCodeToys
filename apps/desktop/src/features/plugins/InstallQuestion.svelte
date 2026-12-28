<!--
  Asked before a plugin is installed, however it was chosen: what it brings
  runs with the user's permissions. Mounted only while asking, so the focus
  goes back to where it was when it is taken away.
-->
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
  import type { InstallQuestion } from "./model";

  interface Props {
    question: InstallQuestion;
    /** Who it is installed for, with the folder when it belongs to one. */
    target: string;
    oninstall: () => void;
    oncancel: () => void;
  }
  let { question, target, oninstall, oncancel }: Props = $props();
</script>

<AlertDialog open onOpenChange={(open) => !open && oncancel()}>
  <AlertDialogContent class="max-h-[88vh] overflow-y-auto">
    <AlertDialogHeader>
      <AlertDialogTitle class="break-all">Install "{question.name}"?</AlertDialogTitle>
      <AlertDialogDescription class="flex flex-col gap-2 break-words">
        <span>
          {question.marketplace
            ? `It comes from the marketplace "${question.marketplace}".`
            : "No marketplace is named, so Claude Code picks one of those you have added."}
          It will be installed for {target}.
        </span>
        <span class="text-fg">A plugin can run code on this computer with your permissions. Install only what you trust.</span>
        {#if question.brings.length > 0}
          <span>It brings:</span>
          {#each question.brings as part (part)}<span class="pl-3">{part}</span>{/each}
        {/if}
        {#if !question.complete}
          <span>{question.brings.length > 0 ? "It may bring more: the rest" : "What it contains"} is not known until it is downloaded.</span>
        {/if}
        {#if question.needs.length > 0}<span>It also needs: {question.needs.join(", ")}.</span>{/if}
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Cancel</AlertDialogCancel>
      <AlertDialogAction onclick={oninstall}>Install</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
