<!--
  Whether Claude is offered a skill. This is the `skillOverrides` setting:
  the skill's own files are not touched.
-->
<script lang="ts">
  import { Card, Label, Select, SelectContent, SelectItem, SelectTrigger, scopeMeta } from "@/design-system";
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

  const choices: Record<string, string> = {
    on: "On: Claude can use it, and you can type its name",
    "name-only": "Claude sees its name but not its description",
    "user-invocable-only": "Only when you type its name",
    off: "Off",
  };

  async function choose(next: string) {
    const change = planVisibility(layers, skill, scope, next);
    if (!("layer" in change) || next === value) return;
    await changes.apply(
      { file: change.layer.file, baseRevision: change.layer.revision ?? null, change: { kind: "jsonEdits", edits: [change.edit] } },
      { feature: "documents", summary: `Changed when the skill "${skill}" is used` },
    );
  }
</script>

{#if settings.data}
  <Card class="flex flex-col gap-2">
    <Label for="skill-visibility" class="text-fg font-medium">Use of this skill</Label>
    <Select type="single" {value} disabled={"blocked" in plan || changes.busy} onValueChange={choose}>
      <SelectTrigger id="skill-visibility" class="w-full">{choices[value] ?? value}</SelectTrigger>
      <SelectContent>
        {#each Object.entries(choices) as [key, label] (key)}<SelectItem value={key} {label}>{label}</SelectItem>{/each}
      </SelectContent>
    </Select>
    <p class="text-fg-muted text-xs">
      {#if "blocked" in plan}
        {plan.blocked}
      {:else}
        Saved in your settings, not in the skill.
        {current ? `Set under "${scopeMeta[current.scope].label}".` : ""}
      {/if}
    </p>
  </Card>
{/if}
