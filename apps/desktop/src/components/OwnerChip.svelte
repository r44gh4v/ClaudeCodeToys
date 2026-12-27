<!--
  Says who something belongs to when that is not the user. The backend
  decides the owner and refuses changes the owner forbids; this only
  explains why the controls to change it are missing.
-->
<script lang="ts" module>
  import type { Owner } from "@/lib/ipc";

  export const ownerMeta: Record<Owner, { label: string; why: string }> = {
    user: { label: "Yours", why: "You created this, so you can change it." },
    project: { label: "Project", why: "Belongs to a project folder. Changes are saved in that project." },
    builtIn: { label: "Built in", why: "Ships with ClaudeCodeToys and cannot be changed. Make a copy to have your own version." },
    plugin: { label: "From a plugin", why: "Comes from a plugin. Turn the plugin off or uninstall it instead." },
    managed: { label: "Organisation", why: "Set by your organisation and cannot be changed here." },
    cli: { label: "Kept by Claude Code", why: "Claude Code keeps this for itself. It changes only through Claude Code's own commands." },
  };
</script>

<script lang="ts">
  import { Chip } from "@/design-system";

  interface Props {
    owner: Owner;
    /** Also show the chip for a project's things, where the level is not already on screen. */
    showProject?: boolean;
  }

  let { owner, showProject = false }: Props = $props();
  const shown = $derived(owner !== "user" && (owner !== "project" || showProject));
</script>

{#if shown}
  <Chip title={ownerMeta[owner].why}>{ownerMeta[owner].label}</Chip>
{/if}
