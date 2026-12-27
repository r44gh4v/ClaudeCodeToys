<!--
  "Start from": the templates a new document of one kind can start from,
  the one that ships with the app and the user's own, each marked with its
  owner. The user's own can be deleted here.
-->
<script lang="ts" module>
  import type { DocTemplate } from "@/lib/ipc";

  /** One value per template: the built-in one and a user one may share a name. */
  export const templateKey = (template: Pick<DocTemplate, "owner" | "name">) => `${template.owner}:${template.name}`;
  export const STARTER_KEY = "builtIn:starter";
</script>

<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import { toast } from "svelte-sonner";
  import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    Button,
    Label,
    RadioGroup,
    RadioGroupItem,
  } from "@/design-system";
  import { ownerMeta } from "@/components/OwnerChip.svelte";
  import { withArticle } from "@/lib/format";
  import { BackendError, backend } from "@/lib/ipc";
  import { refresh } from "@/lib/query";

  interface Props {
    templates: readonly DocTemplate[];
    /** What one document of this kind is called, such as "skill". */
    noun: string;
    value: string;
    onchange: (value: string) => void;
  }

  let { templates, noun, value, onchange }: Props = $props();

  const title = (template: DocTemplate) => (template.owner === "builtIn" ? "Starter outline" : template.name);
  let deleting = $state<DocTemplate | null>(null);

  async function remove() {
    const template = deleting;
    deleting = null;
    if (!template) return;
    try {
      await backend.call("templates_delete", { kind: template.kind, owner: template.owner, name: template.name });
      if (value === templateKey(template)) onchange(STARTER_KEY);
      await refresh("templates_list");
      toast.success(`Deleted the template "${template.name}"`);
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "The template could not be deleted.");
    }
  }
</script>

<div class="flex flex-col gap-2">
  <span id="new-doc-template-label" class="text-fg text-sm leading-none font-medium">Start from</span>
  {#if templates.length <= 1}
    <p class="text-fg-muted text-xs">A short outline to fill in. To start new ones from your own, open {withArticle(noun)} and save it as a template.</p>
  {:else}
    <RadioGroup value={value} onValueChange={(next) => onchange(next)} aria-labelledby="new-doc-template-label" class="gap-1">
      {#each templates as template (templateKey(template))}
        {const id = $derived(`template-${template.owner}-${template.name}`)}
        <div class="hover:bg-hover rounded-control flex items-start gap-2.5 px-2 py-1.5">
          <RadioGroupItem value={templateKey(template)} {id} class="mt-0.5" />
          <Label for={id} class="flex min-w-0 flex-1 flex-col items-start gap-0.5 font-normal">
            <span class="text-fg flex items-center gap-2 font-medium">
              {title(template)}
              <span class="text-fg-muted text-xs font-normal">{ownerMeta[template.owner].label}</span>
            </span>
            <span class="text-fg-muted line-clamp-2 text-xs">{template.summary}</span>
          </Label>
          {#if template.owner === "user"}
            <Button type="button" variant="ghost" size="icon-xs" aria-label={`Delete the template ${template.name}`} title="Delete this template" onclick={() => (deleting = template)}>
              <Trash2 />
            </Button>
          {/if}
        </div>
      {/each}
    </RadioGroup>
  {/if}
</div>

<AlertDialog open={deleting !== null} onOpenChange={(open) => !open && (deleting = null)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Delete the template "{deleting?.name}"?</AlertDialogTitle>
      <AlertDialogDescription>It is removed from ClaudeCodeToys' data folder. Documents you already made from it stay as they are.</AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Keep it</AlertDialogCancel>
      <AlertDialogAction onclick={remove}>Delete</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
