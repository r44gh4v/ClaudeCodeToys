<script lang="ts">
  interface Props {
    rows?: number;
    /** Announced to screen readers. */
    label?: string;
    /** For a list that will stand under a section title, so that nothing moves down when it arrives. */
    titled?: boolean;
  }

  let { rows = 4, label = "Loading", titled = false }: Props = $props();
  const widths = ["w-2/5", "w-3/5", "w-1/3", "w-1/2", "w-2/3"];
</script>

<div role="status" aria-label={label} aria-busy="true" class="flex flex-col gap-3">
  {#if titled}
    <div class="px-row-x"><div class="bg-hover h-4 w-32 animate-pulse rounded-xs"></div></div>
  {/if}
  <div class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" data-rows>
    {#each { length: rows }, index (index)}
      <div class="min-h-row px-row-x py-row-y flex items-center gap-8">
        <div class="flex-1 space-y-2">
          <div class="bg-hover h-3 animate-pulse rounded-xs {widths[index % widths.length]}"></div>
          <div class="bg-hover h-2.5 w-4/5 animate-pulse rounded-xs opacity-60"></div>
        </div>
        <div class="bg-hover rounded-control h-4 w-16 animate-pulse"></div>
      </div>
    {/each}
  </div>
</div>
