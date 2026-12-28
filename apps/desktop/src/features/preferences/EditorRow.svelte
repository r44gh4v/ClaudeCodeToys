<script lang="ts">
  import type { Snippet } from "svelte";
  import { Button, Notice, Row } from "@/design-system";
  import type { Editor } from "./model";

  /**
   * A row with a long editor behind a button: the editor opens under the row,
   * so a dialog it needs (recording a shortcut) is never a dialog in a dialog.
   */
  interface Props {
    id: Editor;
    title: string;
    /** How things stand, in one line. */
    summary: string;
    /** The button's words while the editor is closed, and its accessible name, which begins with them. */
    button: string;
    label: string;
    /** Said whether or not the editor is open: a saved value that could not be read. */
    warning?: { title: string; text: string };
    open: Editor | null;
    children: Snippet;
  }

  let { id, title, summary, button, label, warning, open = $bindable(), children }: Props = $props();
  const shown = $derived(open === id);
</script>

{#snippet details()}
  {#if warning}
    <Notice tone="warning" title={warning.title}>{warning.text}</Notice>
  {/if}
  {#if shown}
    <div id={`editor-${id}`} role="group" aria-label={title} class="mt-3 first:mt-0">
      {@render children()}
    </div>
  {/if}
{/snippet}

<Row {title} description={summary} below={shown || warning ? details : undefined}>
  {#snippet control()}
    <Button
      id={`choose-${id}`}
      variant="outline"
      class="scroll-mt-24"
      aria-label={shown ? `Done with ${title}` : label}
      aria-expanded={shown}
      aria-controls={shown ? `editor-${id}` : undefined}
      onclick={() => (open = shown ? null : id)}
    >
      {shown ? "Done" : button}
    </Button>
  {/snippet}
</Row>
