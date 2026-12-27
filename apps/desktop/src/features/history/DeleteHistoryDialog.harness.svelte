<!-- Gives the dialog the query client the app provides, for its test. -->
<script lang="ts">
  import { QueryClientProvider } from "@tanstack/svelte-query";
  import { queryClient } from "@/lib/query";
  import DeleteHistoryDialog from "./DeleteHistoryDialog.svelte";
</script>

<QueryClientProvider client={queryClient}>
  <DeleteHistoryDialog open={true} />
</QueryClientProvider>
