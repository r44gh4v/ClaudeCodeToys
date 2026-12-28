<!-- Hooks that come with plugins, skills and agents. They are listed here and changed where they come from. -->
<script lang="ts">
  import { Button, Chip, Notice, Row, Section } from "@/design-system";
  import { showHidden } from "@/lib/hidden";
  import type { HookItem } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";

  let { projectRoot }: { projectRoot: string | null } = $props();

  const listed = useCommand("hooks_list", () => ({ environment: session.environment, projectRoot }));
  // Hooks in settings files are listed by the page itself.
  const others = $derived((listed.data?.hooks ?? []).filter((hook) => hook.source !== "settings"));
  const sourceLabel: Record<HookItem["source"], string> = { settings: "Settings", plugin: "Plugin", skill: "Skill", agent: "Agent" };

  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["hook-event"] }), { staleTime: 5 * 60_000 });
  // The moment in plain words; an event nobody has a title for goes by its name.
  const eventTitle = (name: string) => registry.data?.entries.find((entry) => entry.name === name)?.title ?? name;
</script>

{#if listed.error}
  <Notice tone="warning" title="Hooks from plugins, skills and agents could not be listed">
    {listed.error.message}
    <Button variant="outline" size="sm" class="ml-2" onclick={() => listed.refetch()}>Try again</Button>
  </Notice>
{/if}
{#if listed.data && listed.data.problems.length > 0}
  <Notice tone="warning" title="Some hooks are not written in a way Claude Code can use">
    <ul class="flex flex-col gap-1">
      {#each listed.data.problems as problem, index (index)}<li>{problem}</li>{/each}
    </ul>
  </Notice>
{/if}

{#if others.length > 0}
  <Section title="From plugins, skills and agents" count={others.length} description="These come with what provides them and are changed there, not here.">
    {#each others as hook, index (index)}
      {#snippet facts()}
        <code class="text-fg-subtle block basis-full text-xs break-all whitespace-pre-wrap">{showHidden(hook.shown ?? "A kind of hook the app cannot describe.")}</code>
        {#if !hook.active}<Chip tone="warning">Plugin turned off</Chip>{/if}
        {#if hook.warning}<span class="basis-full"><Chip tone="danger" class="whitespace-normal">{hook.warning}</Chip></span>{/if}
      {/snippet}
      {#snippet event()}{#if eventTitle(hook.event) !== hook.event}<code class="text-xs">{hook.event}</code>{/if}{/snippet}
      <div data-testid="provided-hook">
        <Row
          title={eventTitle(hook.event)}
          titleAside={event}
          description={`${sourceLabel[hook.source]}: ${hook.origin}. ${hook.matcher === "" || hook.matcher === "*" ? "Every time." : `Only when ${hook.matcher}.`}`}
          meta={facts}
        />
      </div>
    {/each}
  </Section>
{/if}
