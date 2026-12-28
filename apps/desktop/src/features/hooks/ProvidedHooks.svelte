<!-- Hooks that come with plugins, skills and agents. They are listed here and changed where they come from. -->
<script lang="ts">
  import MiddleEllipsis from "@/components/MiddleEllipsis.svelte";
  import { Chip, CodeText, DetailList, Row, Section } from "@/design-system";
  import { showHidden } from "@/lib/hidden";
  import type { HookItem } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";
  import { matcherWords } from "./model";

  let { projectRoot }: { projectRoot: string | null } = $props();

  const listed = useCommand("hooks_list", () => ({ environment: session.environment, projectRoot }));
  // Hooks in settings files are listed by the page itself.
  const others = $derived((listed.data?.hooks ?? []).filter((hook) => hook.source !== "settings"));
  const sourceLabel: Record<HookItem["source"], string> = { settings: "Settings", plugin: "Plugin", skill: "Skill", agent: "Agent" };

  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["hook-event"] }), { staleTime: 5 * 60_000 });
  // The moment in plain words; an event nobody has a title for goes by its name.
  const eventTitle = (name: string) => registry.data?.entries.find((entry) => entry.name === name)?.title ?? name;
  const when = (matcher: string) => {
    const which = matcherWords(matcher);
    return which === null ? "Every time." : `For ${which}.`;
  };
  // Which rows show their details.
  let opened = $state<Record<number, boolean>>({});
</script>

{#if others.length > 0}
  <Section title="From plugins, skills and agents" count={others.length} description="These come with what provides them and are changed there, not here.">
    {#each others as hook, index (index)}
      {const shown = $derived(showHidden(hook.shown ?? "A kind of hook the app cannot describe."))}
      {#snippet facts()}
        <span class="-mt-0.75 block min-w-0 basis-full"><MiddleEllipsis text={shown} class="text-fg-subtle" /></span>
        {#if !hook.active}<Chip tone="warning">Plugin turned off</Chip>{/if}
        {#if hook.warning}<span class="basis-full"><Chip tone="danger" class="whitespace-normal"><span><CodeText text={hook.warning} /></span></Chip></span>{/if}
      {/snippet}
      {#snippet full()}
        <DetailList compact>
          <dt>What runs</dt>
          <dd><code class="break-all whitespace-pre-wrap">{shown}</code></dd>
          <dt>Only for</dt>
          <dd>{#if matcherWords(hook.matcher) === null}Every time{:else}<code class="break-all">{hook.matcher}</code>{/if}</dd>
        </DetailList>
      {/snippet}
      {#snippet event()}{#if eventTitle(hook.event) !== hook.event}<code class="text-xs">{hook.event}</code>{/if}{/snippet}
      <div data-testid="provided-hook">
        <Row
          title={eventTitle(hook.event)}
          titleAside={event}
          description={`${sourceLabel[hook.source]}: ${hook.origin}. ${when(hook.matcher)}`}
          meta={facts}
          details={full}
          open={opened[index] ?? false}
          onopenchange={(open) => (opened[index] = open)}
        />
      </div>
    {/each}
  </Section>
{/if}
