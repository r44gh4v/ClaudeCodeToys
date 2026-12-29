<!-- The link to a setting's documentation, which opens in the system browser. -->
<script lang="ts">
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import { toast } from "svelte-sonner";
  import { Button } from "@/design-system";
  import { backend } from "@/lib/ipc";

  let { url }: { url: string } = $props();

  const open = () => void backend.call("open_external", { url }).catch(() => toast.error("The browser could not be opened.", { description: url }));
</script>

<Button variant="link" size="sm" class="text-brand-fg px-0" onclick={open}>Documentation <ExternalLink aria-hidden="true" /></Button>
