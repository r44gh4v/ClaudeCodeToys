<!--
  A list beside an editor, while both are still being read: the same split as
  the page that follows, so that nothing jumps.
-->
<script lang="ts">
  import { LoadingRows, isSideBySide } from "@/design-system";

  let { label }: { label: string } = $props();
  const side = $derived(isSideBySide());
  const widths = ["w-2/5", "w-3/5", "w-1/3", "w-1/2", "w-2/3"];
</script>

<div role="status" aria-label={label} aria-busy="true" class="gap-section flex min-w-0 items-start">
  <div class={side ? "w-list shrink-0" : "min-w-0 flex-1"} aria-hidden="true">
    <div class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" data-rows>
      {#each widths as width (width)}
        <div class="px-row-x py-row-y space-y-2">
          <div class="bg-hover h-3 animate-pulse rounded-xs {width}"></div>
          <div class="bg-hover h-2.5 w-4/5 animate-pulse rounded-xs opacity-60"></div>
        </div>
      {/each}
    </div>
  </div>
  {#if side}
    <div class="flex min-w-0 flex-1 flex-col gap-3" aria-hidden="true">
      <div class="px-row-x space-y-2 py-1">
        <div class="bg-hover h-4 w-1/3 animate-pulse rounded-xs"></div>
        <div class="bg-hover h-2.5 w-3/5 animate-pulse rounded-xs opacity-60"></div>
      </div>
      <!-- Its rows are drawn for the eye only: the whole of this is one status. -->
      <div inert><LoadingRows rows={4} /></div>
    </div>
  {/if}
</div>
