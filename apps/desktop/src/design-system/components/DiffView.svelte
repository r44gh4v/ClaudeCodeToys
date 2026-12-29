<script lang="ts">
  import { cn } from "@/lib/cn";
  import { showHidden } from "@/lib/hidden";
  import type { TextDiffResult } from "@/lib/ipc";
  import { quietCommas } from "./diff";

  interface Props {
    diff: TextDiffResult;
    /** Tallest the view grows before scrolling. */
    maxHeight?: string;
  }

  let { diff, maxHeight = "22rem" }: Props = $props();

  const marker = { added: "+", removed: "−", context: " " } as const;
  const described = { added: "added", removed: "removed", context: "unchanged" } as const;

  const hunks = $derived(diff.hunks.map((hunk) => quietCommas(hunk.lines)));
  // A short change is read at a glance: only a long one gets a count of its lines.
  const COUNTED_FROM = 12;
  const long = $derived(hunks.reduce((sum, hunk) => sum + hunk.lines.length, 0) > COUNTED_FROM);
  // The count is of the lines shown as changed.
  const hidden = $derived(hunks.reduce((sum, hunk) => sum + hunk.hidden, 0));
</script>

{#if diff.identical || diff.hunks.length === 0}
  <p class="text-fg-muted bg-sunken rounded-control px-3 py-2">The file content does not change.</p>
{:else}
  <!-- Not squeezed where a dialog has little room, which would cut off its heading: what holds it scrolls. -->
  <div class="bg-sunken rounded-control shrink-0 overflow-hidden border-[length:var(--border-w)]">
    {#if long}
      <div class="text-fg-muted flex items-center gap-3 border-b-[length:var(--border-w)] px-3 py-1.5 text-xs tabular-nums">
        <span class="text-success-fg font-medium">+{diff.added - hidden}</span>
        <span class="text-danger-fg font-medium">−{diff.removed - hidden}</span>
        <span>lines</span>
      </div>
    {/if}
    <!-- Focusable so that a long change can be scrolled with the keyboard. The ring sits inside the frame, which would cut it off. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="overflow-auto py-2 font-mono text-xs leading-(--type-sm-line) focus-visible:-outline-offset-2" style:max-height={maxHeight} role="table" aria-label="Changes" tabindex="0">
      {#each hunks as hunk, hunkIndex (hunkIndex)}
        {#if hunkIndex > 0}
          <div class="text-fg-subtle border-y-[length:var(--border-w)] px-3 text-center select-none" aria-hidden="true">⋯</div>
        {/if}
        {#each hunk.lines as line, lineIndex (lineIndex)}
          <!-- On a tinted row every part takes the row's own text colour: the quiet ones are too faint there. -->
          <div
            role="row"
            class={cn(
              "flex",
              line.kind === "added" && "bg-diff-add text-diff-add-fg font-medium",
              line.kind === "removed" && "bg-diff-del text-diff-del-fg font-medium",
              line.kind === "context" && "text-fg-muted",
            )}
          >
            <span class="w-8 shrink-0 text-center select-none" role="cell">
              <span aria-hidden="true">{marker[line.kind]}</span><span class="sr-only">{described[line.kind]}</span>
            </span>
            <span class="min-w-0 flex-1 pr-4 whitespace-pre-wrap wrap-anywhere" role="cell">{showHidden(line.text)}</span>
          </div>
        {/each}
      {/each}
    </div>
  </div>
{/if}
