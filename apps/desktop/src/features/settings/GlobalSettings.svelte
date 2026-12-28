<!-- The rows of the settings Claude Code keeps in its own file, shown and never changed here. -->
<script lang="ts">
  import { untrack } from "svelte";
  import DocLink from "@/components/settings/DocLink.svelte";
  import KeyFact from "@/components/settings/KeyFact.svelte";
  import { rowWords } from "@/components/settings/model";
  import { summarise } from "@/components/value/describe";
  import { DetailList, Row } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { titleFromKey } from "@/lib/format";
  import type { CapabilityEntry, JsonValue } from "@/lib/ipc";
  import { session } from "@/stores/session.svelte";

  interface Props {
    rows: readonly CapabilityEntry[];
    values: JsonValue;
    /** The setting a link or the search box asked for. */
    focusKey: string | null;
  }

  let { rows, values, focusKey }: Props = $props();

  const stored = $derived((typeof values === "object" && values !== null && !Array.isArray(values) ? values : {}) as Record<string, JsonValue>);

  const reveal = (wanted: boolean) => (node: HTMLElement) => {
    if (!wanted) return;
    node.scrollIntoView({ block: "center" });
    untrack(() => node.querySelector<HTMLElement>("[data-row-title]")?.focus({ preventScroll: true }));
  };
</script>

{#each rows as entry (entry.name)}
  {const words = $derived(rowWords(entry))}
  {const value = $derived(stored[entry.name] === undefined ? "Not set" : summarise(stored[entry.name]))}
  <div {@attach reveal(entry.name === focusKey)} class={cn("transition-colors duration-700", entry.name === focusKey && "bg-brand-subtle")} data-setting={entry.name}>
    <Row title={entry.title ?? titleFromKey(entry.name)} description={words.description || undefined} code={session.advanced ? entry.name : undefined}>
      {#snippet control()}
        <span class="text-fg-muted max-w-56 truncate tabular-nums" title={value}>{value}</span>
      {/snippet}
      {#snippet details()}
        <div class="flex flex-col gap-3">
          {#if words.longDescription}<p class="max-w-[68ch] text-xs wrap-break-word">{words.longDescription}</p>{/if}
          <DetailList compact>
            <KeyFact name={entry.name} />
            <dt>File</dt>
            <dd><code>~/.claude.json</code></dd>
          </DetailList>
          {#if entry.docUrl}<div><DocLink url={entry.docUrl} /></div>{/if}
        </div>
      {/snippet}
    </Row>
  </div>
{/each}
