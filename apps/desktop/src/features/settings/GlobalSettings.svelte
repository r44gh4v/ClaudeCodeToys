<!-- Settings Claude Code keeps in its own file, shown and never changed here. -->
<script lang="ts">
  import LongDescription from "@/components/settings/LongDescription.svelte";
  import { rowWords } from "@/components/settings/model";
  import { Row, Section } from "@/design-system";
  import { summarise } from "@/components/value/describe";
  import { cn } from "@/lib/cn";
  import { titleFromKey } from "@/lib/format";
  import type { CapabilityEntry, JsonValue } from "@/lib/ipc";

  interface Props {
    rows: readonly CapabilityEntry[];
    values: JsonValue;
    /** The setting a link or the search box asked for. */
    focusKey: string | null;
  }

  let { rows, values, focusKey }: Props = $props();

  const stored = $derived((typeof values === "object" && values !== null && !Array.isArray(values) ? values : {}) as Record<string, JsonValue>);

  function reveal(node: HTMLElement, wanted: boolean) {
    const show = (now: boolean) => {
      if (now) node.scrollIntoView({ block: "center" });
    };
    show(wanted);
    return { update: show };
  }
</script>

<Section title="Kept by Claude Code itself" description="These live in ~/.claude.json. Change them with /config inside Claude Code.">
  {#each rows as entry (entry.name)}
    <div use:reveal={entry.name === focusKey} class={cn("transition-colors duration-700", entry.name === focusKey && "bg-brand-subtle")} data-setting={entry.name}>
      {const words = $derived(rowWords(entry))}
      {const title = $derived(entry.title ?? titleFromKey(entry.name))}
      {#snippet below()}
        {#if words.longDescription}<LongDescription text={words.longDescription} {title} />{/if}
      {/snippet}
      <Row {title} description={words.description || undefined} below={words.longDescription ? below : undefined}>
        {#snippet meta()}<code class="text-fg-muted text-xs">{entry.name}</code>{/snippet}
        {#snippet control()}
          <span class="text-fg-muted max-w-56 truncate tabular-nums">{stored[entry.name] === undefined ? "Not set" : summarise(stored[entry.name])}</span>
        {/snippet}
      </Row>
    </div>
  {/each}
</Section>
