<!-- What each settings file says about the same setting, side by side. -->
<script lang="ts">
  import { brokenFiles, compareRows, valueText } from "@/components/settings/model";
  import { columnWords } from "@/components/levels";
  import { Card, EmptyState, Section, Switch, scopeOrder } from "@/design-system";
  import { titleFromKey } from "@/lib/format";
  import type { CapabilityEntry, SettingsOverview } from "@/lib/ipc";

  interface Props {
    overview: SettingsOverview;
    entries: readonly CapabilityEntry[];
    project?: string | null;
  }

  let { overview, entries, project = null }: Props = $props();

  let onlyDifferent = $state(false);
  const scopes = $derived(scopeOrder.filter((scope) => overview.layers.some((layer) => layer.scope === scope && layer.exists)));
  const all = $derived(compareRows(entries, overview));
  const rows = $derived(all.filter((row) => !onlyDifferent || row.differs));
  // Levels with a file that cannot be read: an empty cell of theirs does not mean "not set".
  const unread = $derived(new Set(brokenFiles(overview, "effective").map((layer) => layer.scope)));
  const settings = $derived(new Map(entries.filter((entry) => entry.kind === "setting").map((entry) => [entry.name, entry])));
  /** The plain title, where something describes the key; its own name is the only other. */
  const title = (entry: CapabilityEntry | undefined) => (entry ? (entry.title ?? (entry.status === "undocumented" ? null : titleFromKey(entry.name))) : null);
</script>

<!-- With nothing to compare there is nothing to count or to narrow down. -->
<Section title="Compare files" count={all.length > 0 ? rows.length : undefined} plain>
  {#if all.length > 0}
    <label class="text-fg-muted px-row-x flex w-fit items-center gap-2 whitespace-nowrap">
      Only where files disagree
      <Switch checked={onlyDifferent} onCheckedChange={(checked) => (onlyDifferent = checked)} />
    </label>
  {/if}
  {#if rows.length === 0}
    <Card>
      <EmptyState
        title="Nothing to compare"
        description={onlyDifferent ? "No setting has different values in different files." : unread.size > 0 ? "No settings file that can be read holds anything." : "No settings file holds anything yet."}
      />
    </Card>
  {:else}
    <div class="bg-surface rounded-surface shadow-control overflow-x-auto border-[length:var(--border-w)]">
      <table class="w-full text-left text-xs">
        <thead>
          <tr class="text-fg-muted border-line-subtle border-b-[length:var(--border-w)]">
            <th scope="col" class="pl-row-x py-3 pr-4 font-medium">Setting</th>
            {#each scopes as scope (scope)}<th scope="col" class="last:pr-row-x py-3 pr-4 font-medium">{columnWords(scope, project)}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each rows as row (row.key)}
            {const entry = $derived(settings.get(row.key))}
            {const words = $derived(title(entry))}
            <tr class="border-line-subtle not-last:border-b-[length:var(--border-w)] align-top">
              <th scope="row" class="text-fg pl-row-x min-w-40 py-3 pr-4 font-normal wrap-anywhere">
                {#if words}<span class="block font-medium">{words}</span>{/if}
                <code class={words ? "text-fg-subtle mt-0.75 block" : "block"}>{row.key}</code>
              </th>
              {#each scopes as scope (scope)}
                {const cell = $derived(row.cells[scope])}
                <td class="text-fg-muted last:pr-row-x max-w-56 min-w-24 py-3 pr-4 wrap-anywhere">
                  {cell === undefined ? (unread.has(scope) ? "Not known" : "–") : cell.hidden ? "••••••••" : valueText(cell.value, entry, row.key)}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</Section>
