<!--
  Keeps the text of an open document as a template, under a name of the
  user's choosing. A name already used for this kind replaces that template,
  and the dialog says so before it happens.
-->
<script lang="ts">
  import { toast } from "svelte-sonner";
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Input, Label, Notice } from "@/design-system";
  import { BackendError, type DocKind, type DocTemplate, backend } from "@/lib/ipc";
  import { withArticle } from "@/lib/format";
  import { refresh } from "@/lib/query";

  interface Request {
    kind: DocKind;
    /** What one document of this kind is called, such as "skill". */
    noun: string;
    text: string;
    /** The name to suggest. */
    name: string;
  }

  interface Props {
    request: Request | null;
    /** The user's templates, to warn before one is replaced. */
    existing: readonly DocTemplate[];
    onclose: () => void;
  }

  let { request, existing, onclose }: Props = $props();
  let name = $state("");
  let busy = $state(false);

  $effect(() => {
    if (request) name = request.name;
  });

  const replacing = $derived(request !== null && existing.some((template) => template.owner === "user" && template.kind === request.kind && template.name === name.trim()));

  async function save() {
    if (!request) return;
    busy = true;
    try {
      const saved = await backend.call("templates_save", { kind: request.kind, name: name.trim(), text: request.text, replace: replacing });
      await refresh("templates_list");
      toast.success(`Saved as the template "${saved.name}"`, { description: `New ${request.noun}s can start from it.` });
      onclose();
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "The template could not be saved.");
    } finally {
      busy = false;
    }
  }
</script>

<Dialog open={request !== null} onOpenChange={(open) => !open && onclose()}>
  <DialogContent class="sm:max-w-md">
    {#if request}
      <form
        class="flex flex-col gap-4"
        onsubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <DialogHeader>
          <DialogTitle>Save as a template</DialogTitle>
          <DialogDescription>
            New {request.noun}s can start from this text, as it is in the editor now. Templates are kept in ClaudeCodeToys' own data folder, apart from your
            {request.noun}s, and nothing in one ever runs.
          </DialogDescription>
        </DialogHeader>
        <div class="flex flex-col gap-1.5">
          <Label for="template-name">Template name</Label>
          <Input id="template-name" bind:value={name} placeholder="lowercase-with-hyphens" spellcheck={false} autocomplete="off" class="font-mono" />
          <p class="text-fg-muted text-xs">Lowercase letters, digits, hyphens and underscores.</p>
        </div>
        {#if replacing}
          <Notice tone="warning">You already have {withArticle(request.noun)} template called "{name.trim()}". Saving replaces it.</Notice>
        {/if}
        <DialogFooter>
          <Button type="button" variant="outline" onclick={onclose}>Cancel</Button>
          <Button type="submit" disabled={busy || !name.trim()}>{replacing ? "Replace template" : "Save template"}</Button>
        </DialogFooter>
      </form>
    {/if}
  </DialogContent>
</Dialog>
