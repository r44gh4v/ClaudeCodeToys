<!-- What each settings file says about the same setting, side by side. -->
<script lang="ts">
  import { EmptyState, Section, Switch, scopeMeta, scopeOrder } from "@/design-system";
  import { compareRows } from "@/components/settings/model";
  import { summarise } from "@/components/value/describe";
  import type { CapabilityEntry, SettingsOverview } from "@/lib/ipc";

  let { overview, entries }: { overview: SettingsOverview; entries: readonly CapabilityEntry[] } = $props();

  let onlyDifferent = $state(false);
  const scopes = $derived(scopeOrder.filter((scope) => overview.layers.some((layer) => layer.scope === scope && layer.exists)));
  const rows = $derived(compareRows(entries, overview).filter((row) => !onlyDifferent || row.differs));
</script>

<label class="text-fg-muted flex items-center gap-2">
  <Switch size="sm" checked={onlyDifferent} onCheckedChange={(checked) => (onlyDifferent = checked)} />
  Only where files disagree
</label>

{#if rows.length === 0}
  <EmptyState title="Nothing to compare" description={onlyDifferent ? "No setting has different values in different files." : "No settings file holds anything yet."} />
{:else}
  <Section title="Compare files" plain>
    <div class="overflow-auto">
      <table class="w-full text-left text-xs">
        <thead>
          <tr class="text-fg-muted">
            <th scope="col" class="py-1.5 pr-4">Setting</th>
            {#each scopes as scope (scope)}<th scope="col" class="py-1.5 pr-4">{scopeMeta[scope].label}</th>{/each}
          </tr>
        </thead>
        <tbody class="divide-line-subtle divide-y">
          {#each rows as row (row.key)}
            <tr>
              <th scope="row" class="text-fg py-1.5 pr-4 font-mono font-normal">{row.key}</th>
              {#each scopes as scope (scope)}
                {const cell = $derived(row.cells[scope])}
                <td class="text-fg-muted max-w-56 truncate py-1.5 pr-4">{cell === undefined ? "" : cell.hidden ? "••••••••" : summarise(cell.value)}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </Section>
{/if}
