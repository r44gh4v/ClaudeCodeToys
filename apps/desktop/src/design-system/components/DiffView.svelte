<script lang="ts">
  import { cn } from "@/lib/cn";
  import { showHidden } from "@/lib/hidden";
  import type { TextDiffResult } from "@/lib/ipc";

  interface Props {
    diff: TextDiffResult;
    /** Tallest the view grows before scrolling. */
    maxHeight?: string;
  }

  let { diff, maxHeight = "22rem" }: Props = $props();

  const marker = { added: "+", removed: "−", context: " " } as const;
  const described = { added: "added", removed: "removed", context: "unchanged" } as const;
</script>

{#if diff.identical || diff.hunks.length === 0}
  <p class="text-fg-muted bg-sunken rounded-control px-3 py-2">The file content does not change.</p>
{:else}
  <div class="rounded-control overflow-hidden border">
    <div class="text-fg-muted bg-sunken flex items-center gap-3 border-b px-3 py-1.5 text-xs tabular-nums">
      <span class="text-success-fg font-medium">+{diff.added}</span>
      <span class="text-danger-fg font-medium">−{diff.removed}</span>
      <span>lines</span>
    </div>
    <!-- Focusable so that a long change can be scrolled with the keyboard. The ring sits inside the frame, which would cut it off. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="overflow-auto font-mono text-xs leading-5 focus-visible:-outline-offset-2" style:max-height={maxHeight} role="table" aria-label="Changes" tabindex="0">
      {#each diff.hunks as hunk, hunkIndex (hunkIndex)}
        {#if hunkIndex > 0}
          <div class="text-fg-subtle bg-sunken border-y px-3 text-center select-none" aria-hidden="true">⋯</div>
        {/if}
        {#each hunk.lines as line, lineIndex (lineIndex)}
          <div
            role="row"
            class={cn(
              "flex min-w-max",
              line.kind === "added" && "bg-success-subtle",
              line.kind === "removed" && "bg-danger-subtle",
            )}
          >
            <!-- On a tinted row the quietest text colour is too faint, so line numbers there use the next one up. -->
            <span class={cn("w-10 shrink-0 px-1.5 text-right tabular-nums select-none", line.kind === "context" ? "text-fg-subtle" : "text-fg-muted")} role="cell">{line.oldLine ?? ""}</span>
            <span class={cn("w-10 shrink-0 px-1.5 text-right tabular-nums select-none", line.kind === "context" ? "text-fg-subtle" : "text-fg-muted")} role="cell">{line.newLine ?? ""}</span>
            <span
              class={cn("w-5 shrink-0 text-center select-none", line.kind === "added" && "text-success-fg", line.kind === "removed" && "text-danger-fg")}
              role="cell"
            >
              <span aria-hidden="true">{marker[line.kind]}</span><span class="sr-only">{described[line.kind]}</span>
            </span>
            <span class="text-fg pr-4 whitespace-pre" role="cell">{showHidden(line.text)}</span>
          </div>
        {/each}
      {/each}
    </div>
  </div>
{/if}
