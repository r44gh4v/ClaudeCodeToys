<!--
  Whether Claude is offered a skill. This is the `skillOverrides` setting:
  the skill's own files are not touched.
-->
<script lang="ts">
  import { Row, Section, Select, SelectContent, SelectItem, SelectTrigger, scopeSentence } from "@/design-system";
  import { type ConfigScope, type SettingsLayerInfo } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";
  import { session } from "@/stores/session.svelte";
  import { planVisibility, visibilityOf } from "./model";

  interface Props {
    skill: string;
    scope: ConfigScope;
    projectRoot: string | null;
  }
  let { skill, scope, projectRoot }: Props = $props();

  const settings = useCommand("settings_overview", () => ({ environment: session.environment, projectRoot }));
  const layers = $derived<readonly SettingsLayerInfo[]>(settings.data?.layers ?? []);
  const current = $derived(visibilityOf(layers, skill));
  const value = $derived(current?.value ?? "on");
  const plan = $derived(planVisibility(layers, skill, scope, value));

  const choices: Record<string, { label: string; means?: string }> = {
    on: { label: "Claude and you", means: "Claude can use it, and you can type its name" },
    "name-only": { label: "Claude sees only its name", means: "It can still choose it, without the description" },
    "user-invocable-only": { label: "Only you", means: "Used only when you type its name" },
    off: { label: "Nobody (off)" },
  };

  const note = $derived(
    "blocked" in plan
      ? plan.blocked
      : `Saved in your settings, not in the skill.${current ? ` Set for ${scopeSentence(current.scope, "this project")}.` : ""}`,
  );

  async function choose(next: string) {
    const change = planVisibility(layers, skill, scope, next);
    if (!("layer" in change) || next === value) return;
    await changes.apply(
      { file: change.layer.file, baseRevision: change.layer.revision ?? null, change: { kind: "jsonEdits", edits: [change.edit] } },
      { feature: "documents", summary: `Changed when the skill "${skill}" is used` },
    );
  }
</script>

{#snippet control()}
  <Select type="single" {value} disabled={"blocked" in plan || changes.busy} onValueChange={choose}>
    <SelectTrigger aria-label="Who can use this skill" class="w-64 max-w-full">{choices[value]?.label ?? value}</SelectTrigger>
    <SelectContent>
      {#each Object.entries(choices) as [key, choice] (key)}
        <SelectItem value={key} label={choice.label}>
          <div class="min-w-0">
            <div>{choice.label}</div>
            {#if choice.means}<div class="text-fg-muted text-xs whitespace-normal">{choice.means}</div>{/if}
          </div>
        </SelectItem>
      {/each}
    </SelectContent>
  </Select>
{/snippet}

{#if settings.data}
  <Section>
    <Row title="Who can use this skill" description={note} {control} />
  </Section>
{/if}
