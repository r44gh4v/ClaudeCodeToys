<script lang="ts">
  interface Props {
    rows?: number;
    /** Announced to screen readers. */
    label?: string;
  }

  let { rows = 4, label = "Loading" }: Props = $props();
  const widths = ["w-2/5", "w-3/5", "w-1/3", "w-1/2", "w-2/3"];
</script>

<div role="status" aria-label={label} aria-busy="true" class="divide-line-subtle bg-surface rounded-surface divide-y border-[length:var(--border-w)]">
  {#each { length: rows }, index (index)}
    <div class="flex items-center gap-4 px-4 py-3.5">
      <div class="flex-1 space-y-2">
        <div class="bg-hover h-3 animate-pulse rounded-xs {widths[index % widths.length]}"></div>
        <div class="bg-hover h-2.5 w-4/5 animate-pulse rounded-xs opacity-60"></div>
      </div>
      <div class="bg-hover h-6 w-24 animate-pulse rounded-xs"></div>
    </div>
  {/each}
</div>
