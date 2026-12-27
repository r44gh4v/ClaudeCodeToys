<!-- Gives the notice the query client the app provides, for its test. -->
<script lang="ts">
  import { QueryClientProvider } from "@tanstack/svelte-query";
  import { queryClient } from "@/lib/query";
  import DatabaseNotice from "./DatabaseNotice.svelte";
</script>

<QueryClientProvider client={queryClient}>
  <DatabaseNotice />
</QueryClientProvider>
