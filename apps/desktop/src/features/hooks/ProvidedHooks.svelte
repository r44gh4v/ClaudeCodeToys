<!-- Hooks that come with plugins, skills and agents. They are listed here and changed where they come from. -->
<script lang="ts">
  import { Chip, CodeText, DetailList, Row, Section } from "@/design-system";
  import { showHidden } from "@/lib/hidden";
  import type { HookItem } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";
  import { hookTitle, kindWord, matcherWords } from "./model";

  let { projectRoot }: { projectRoot: string | null } = $props();

  const listed = useCommand("hooks_list", () => ({ environment: session.environment, projectRoot }));
  // Hooks in settings files are listed by the page itself.
  const others = $derived((listed.data?.hooks ?? []).filter((hook) => hook.source !== "settings"));
  const sourceWord: Record<HookItem["source"], string> = { settings: "settings", plugin: "plugin", skill: "skill", agent: "agent" };

  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["hook-event"] }), { staleTime: 5 * 60_000 });
  // The moment in plain words, to follow a name; an event nobody has a title for goes by its own.
  function moment(name: string): string {
    const title = registry.data?.entries.find((entry) => entry.name === name)?.title;
    return title ? title.charAt(0).toLowerCase() + title.slice(1) : name;
  }
  // Which rows show their details.
  let opened = $state<Record<number, boolean>>({});
</script>

{#if others.length > 0}
  <Section title="From plugins, skills and agents" count={others.length} description="These come with what provides them and are changed there, not here.">
    {#each others as hook, index (index)}
      {const shown = $derived(showHidden(hook.shown ?? "A kind of hook the app cannot describe."))}
      {#snippet facts()}
        {#if !hook.active}<Chip tone="warning">Plugin turned off</Chip>{/if}
        {#if hook.warning}<span class="basis-full"><Chip tone="danger" class="whitespace-normal"><span><CodeText text={hook.warning} /></span></Chip></span>{/if}
      {/snippet}
      {#snippet full()}
        <DetailList>
          <dt>What runs</dt>
          <dd><code class="break-all whitespace-pre-wrap">{shown}</code></dd>
          <dt>Event</dt>
          <dd><code class="break-all">{hook.event}</code></dd>
          <dt>Only for</dt>
          <dd>{#if matcherWords(hook.matcher) === null}Every time{:else}<code class="break-all">{hook.matcher}</code>{/if}</dd>
        </DetailList>
      {/snippet}
      <div data-testid="provided-hook">
        <Row
          title={hookTitle(kindWord(hook.kind), hook.matcher)}
          description={`${hook.origin ?? "An unnamed"} ${sourceWord[hook.source]}, ${moment(hook.event)}`}
          meta={!hook.active || hook.warning ? facts : undefined}
          details={full}
          open={opened[index] ?? false}
          onopenchange={(open) => (opened[index] = open)}
        />
      </div>
    {/each}
  </Section>
{/if}
