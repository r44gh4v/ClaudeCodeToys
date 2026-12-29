<!-- A setting's name in the file, with a button that copies it. For a `DetailList`. -->
<script lang="ts">
  import Copy from "@lucide/svelte/icons/copy";
  import { toast } from "svelte-sonner";
  import { Button } from "@/design-system";

  let { name }: { name: string } = $props();

  const copy = () => void navigator.clipboard.writeText(name).catch(() => toast.error("The key could not be copied."));
</script>

<dt>Setting name</dt>
<dd>
  <code class="wrap-anywhere">{name}</code>
  <Button variant="ghost" size="icon-sm" class="-my-1.5 align-middle" aria-label="Copy the key" title="Copy the key" onclick={copy}><Copy /></Button>
</dd>
