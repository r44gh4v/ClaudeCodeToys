<!--
  The longer explanation of a setting whose row shows one sentence, for rows
  without a menu of their own.
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { Button } from "@/design-system";
  import { cn } from "@/lib/cn";

  let { text, title }: { text: string; title: string } = $props();

  let open = $state(false);
</script>

<div class="flex flex-col items-start gap-1">
  <Button variant="ghost" size="sm" aria-expanded={open} aria-label={`More about this setting: ${title}`} onclick={() => (open = !open)}>
    More about this setting
    <ChevronDown class={cn("transition-transform", open && "rotate-180")} />
  </Button>
  {#if open}<p class="text-fg-muted max-w-[70ch] text-xs break-words">{text}</p>{/if}
</div>
