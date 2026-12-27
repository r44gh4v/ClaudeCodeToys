<!-- The other files in a skill's folder. -->
<script lang="ts">
  import { Chip } from "@/design-system";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";

  let { source, projectRoot }: { source: string; projectRoot: string | null } = $props();

  const listed = useCommand("docs_skill_files", () => ({ environment: session.environment, projectRoot, kind: "skill" as const, source }));
  const size = (bytes: number) => (bytes < 1024 ? `${bytes} B` : `${Math.round(bytes / 1024)} KB`);
</script>

{#if listed.error}
  <p class="text-fg-muted text-xs">The other files in this skill's folder could not be listed. {listed.error.message}</p>
{:else if listed.data && listed.data.files.length > 0}
  <div>
    <h3 class="text-fg mb-1.5 text-base">Other files in this skill</h3>
    <ul aria-label="Other files in this skill" class="divide-line-subtle rounded-control divide-y border">
      {#each listed.data.files as file (file.path)}
        <li class="flex items-center gap-3 px-3 py-2">
          <code class="text-fg min-w-0 flex-1 text-xs break-all">{file.path}</code>
          {#if file.link}<Chip title="Leads somewhere else, so it is not followed">Link</Chip>{:else}<span class="text-fg-subtle text-xs tabular-nums">{size(file.sizeBytes)}</span>{/if}
        </li>
      {/each}
    </ul>
    {#if listed.data.truncated}<p class="text-fg-muted mt-1 text-xs">There are more files than are listed here.</p>{/if}
  </div>
{/if}
