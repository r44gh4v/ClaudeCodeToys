<!--
  Says, while a name is being typed, that Claude Code would pass the file over
  or use it in place of another. The backend decides; this only shows it.
-->
<script lang="ts">
  import { Notice } from "@/design-system";
  import type { ConfigScope, DocKind } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";

  interface Props {
    kind: DocKind;
    scope: ConfigScope;
    name: string;
    projectRoot: string | null;
    /** The document being copied or renamed. */
    source?: string | null;
    /** The source is renamed, so it is gone afterwards. */
    renaming?: boolean;
  }

  let { kind, scope, name, projectRoot, source = null, renaming = false }: Props = $props();

  // Asked shortly after typing stops: the backend reads the folders.
  let wanted = $state("");
  $effect(() => {
    const next = name.trim();
    const timer = setTimeout(() => (wanted = next), 250);
    return () => clearTimeout(timer);
  });
  const warnings = useCommand(
    "docs_check_name",
    () => ({ environment: session.environment, projectRoot, kind, scope, name: wanted, source, renaming }),
    { enabled: () => wanted !== "" && (kind === "skill" || kind === "command" || kind === "agent") },
  );
</script>

<div aria-live="polite">
  {#each (wanted === name.trim() ? warnings.data : undefined) ?? [] as warning (warning)}
    <Notice tone="warning">{warning}</Notice>
  {/each}
</div>
