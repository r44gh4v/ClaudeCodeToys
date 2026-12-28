<script lang="ts">
  import { QueryClientProvider } from "@tanstack/svelte-query";
  import { onMount } from "svelte";
  import { Toaster, TooltipProvider } from "@/design-system";
  import AppShell from "@/layouts/AppShell.svelte";
  import { queryClient } from "@/lib/query";
  import { lookAgainOnFocus } from "@/stores/look-again";
  import { session } from "@/stores/session.svelte";
  import { welcome } from "@/stores/welcome.svelte";
  import { appearance } from "@/themes/appearance.svelte";

  onMount(() => {
    // Adopt the saved choices; the local copies already painted the first frame.
    void appearance.restore();
    void session.restore();
    void welcome.restore();
    return lookAgainOnFocus();
  });
</script>

<QueryClientProvider client={queryClient}>
  <TooltipProvider delayDuration={350}>
    <AppShell />
    <Toaster position="bottom-center" closeButton />
  </TooltipProvider>
</QueryClientProvider>
