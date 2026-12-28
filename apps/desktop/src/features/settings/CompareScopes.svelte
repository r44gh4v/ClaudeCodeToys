<!-- What each settings file says about the same setting, side by side. -->
<script lang="ts">
  import { Card, EmptyState, Section, Switch, scopeMeta, scopeOrder } from "@/design-system";
  import { compareRows } from "@/components/settings/model";
  import { summarise } from "@/components/value/describe";
  import type { CapabilityEntry, SettingsOverview } from "@/lib/ipc";

  let { overview, entries }: { overview: SettingsOverview; entries: readonly CapabilityEntry[] } = $props();

  let onlyDifferent = $state(false);
  const scopes = $derived(scopeOrder.filter((scope) => overview.layers.some((layer) => layer.scope === scope && layer.exists)));
  const rows = $derived(compareRows(entries, overview).filter((row) => !onlyDifferent || row.differs));
</script>

<Section title="Compare files" count={rows.length} plain>
  <label class="text-fg-muted px-row-x flex w-fit items-center gap-2">
    <Switch checked={onlyDifferent} onCheckedChange={(checked) => (onlyDifferent = checked)} />
    Only where files disagree
  </label>
  {#if rows.length === 0}
    <Card><EmptyState title="Nothing to compare" description={onlyDifferent ? "No setting has different values in different files." : "No settings file holds anything yet."} /></Card>
  {:else}
    <div class="bg-surface rounded-surface shadow-control overflow-x-auto border-[length:var(--border-w)]">
      <table class="w-full text-left text-xs">
        <thead>
          <tr class="text-fg-muted border-line-subtle border-b-[length:var(--border-w)]">
            <th scope="col" class="pl-row-x py-3 pr-4 font-medium">Setting</th>
            {#each scopes as scope (scope)}<th scope="col" class="last:pr-row-x py-3 pr-4 font-medium">{scopeMeta[scope].label}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each rows as row (row.key)}
            <tr class="border-line-subtle not-last:border-b-[length:var(--border-w)] align-top">
              <th scope="row" class="text-fg pl-row-x min-w-40 py-3 pr-4 font-mono font-normal wrap-anywhere">{row.key}</th>
              {#each scopes as scope (scope)}
                {const cell = $derived(row.cells[scope])}
                <td class="text-fg-muted last:pr-row-x max-w-56 min-w-24 py-3 pr-4 wrap-anywhere">{cell === undefined ? "" : cell.hidden ? "••••••••" : summarise(cell.value)}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</Section>
