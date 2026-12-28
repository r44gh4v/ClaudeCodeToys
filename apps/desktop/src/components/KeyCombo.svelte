<script lang="ts">
  import { Kbd } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { comboLabels, comboSpoken } from "@/lib/keys";
  import { platform } from "@/stores/platform.svelte";

  /** A key combination in its stored form, shown as key caps for this platform. */
  let { combo, class: className }: { combo: string; class?: string } = $props();

  const labels = $derived(comboLabels(combo, platform.os));
</script>

<!-- The caps are for the eye; a screen reader hears the keys in words. -->
<span class={cn("inline-flex items-center", className)} data-combo={combo}>
  <span class="inline-flex items-center gap-[calc(var(--spacing)*0.75)]" aria-hidden="true">
    {#each labels as label, index (index)}<Kbd>{label}</Kbd>{/each}
  </span>
  <span class="sr-only">{comboSpoken(combo, platform.os)}</span>
</span>
