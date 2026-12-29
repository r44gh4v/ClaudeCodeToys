<!-- The other files in a skill's folder. -->
<script lang="ts">
  import { Chip, Section } from "@/design-system";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";

  let { source, projectRoot }: { source: string; projectRoot: string | null } = $props();

  const listed = useCommand("docs_skill_files", () => ({ environment: session.environment, projectRoot, kind: "skill" as const, source }));
  const size = (bytes: number) => (bytes < 1024 ? `${bytes} B` : `${Math.round(bytes / 1024)} KB`);
</script>

{#if listed.error}
  <p class="text-fg-muted px-row-x text-xs">The other files in this skill's folder could not be listed. {listed.error.message}</p>
{:else if listed.data && listed.data.files.length > 0}
  <div class="flex flex-col gap-2">
    <!-- A count of a list that was cut short would be wrong. -->
    <Section title="Other files in this skill" count={listed.data.truncated ? undefined : listed.data.files.length}>
      <ul aria-label="Other files in this skill" data-rows>
        {#each listed.data.files as file (file.path)}
          <li class="px-row-x flex items-center gap-3 py-3">
            <code class="text-fg min-w-0 flex-1 text-xs break-all">{file.path}</code>
            {#if file.link}<Chip title="Leads somewhere else, so it is not followed">Link</Chip>{:else}<span class="text-fg-muted text-xs tabular-nums">{size(file.sizeBytes)}</span>{/if}
          </li>
        {/each}
      </ul>
    </Section>
    {#if listed.data.truncated}<p class="text-fg-muted px-row-x text-xs">There are more files than are listed here.</p>{/if}
  </div>
{/if}
