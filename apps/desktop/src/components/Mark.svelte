<!--
  The app's mark: a switch that is on, in an ink square. It stands in until
  the project has a logo, and is drawn from tokens alone, so another look
  changes it too. It is decoration: whatever shows it also says the name.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";

  let { class: className }: { class?: string } = $props();
</script>

<span class={cn("bg-fg rounded-xs forced-color-adjust-none grid size-5 shrink-0 place-items-center", className)} aria-hidden="true">
  <span class="bg-titlebar rounded-pill flex h-2 w-3.25 items-center justify-end px-0.5">
    <span class="bg-fg rounded-pill size-1.25"></span>
  </span>
</span>
