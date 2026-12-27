<!-- Settings Claude Code keeps in its own file, shown and never changed here. -->
<script lang="ts">
  import { Row, Section } from "@/design-system";
  import { summarise } from "@/components/value/describe";
  import { titleFromKey } from "@/lib/format";
  import type { CapabilityEntry, JsonValue } from "@/lib/ipc";

  interface Props {
    entries: readonly CapabilityEntry[];
    values: JsonValue;
    search: string;
    onlySet: boolean;
  }

  let { entries, values, search, onlySet }: Props = $props();

  const stored = $derived((typeof values === "object" && values !== null && !Array.isArray(values) ? values : {}) as Record<string, JsonValue>);
  const rows = $derived(
    entries.filter((entry) => {
      if (entry.kind !== "setting" || !entry.globalConfig) return false;
      if (onlySet && stored[entry.name] === undefined) return false;
      const needle = search.trim().toLowerCase();
      return !needle || `${entry.name} ${entry.title ?? ""} ${entry.description}`.toLowerCase().includes(needle);
    }),
  );
</script>

{#if rows.length > 0}
  <Section title="Kept by Claude Code itself" description="These live in ~/.claude.json. Change them with /config inside Claude Code.">
    {#each rows as entry (entry.name)}
      <Row title={entry.title ?? titleFromKey(entry.name)} description={entry.description || undefined}>
        {#snippet meta()}<code class="text-fg-muted text-xs">{entry.name}</code>{/snippet}
        {#snippet control()}
          <span class="text-fg-muted max-w-56 truncate tabular-nums">{stored[entry.name] === undefined ? "Not set" : summarise(stored[entry.name])}</span>
        {/snippet}
      </Row>
    {/each}
  </Section>
{/if}
