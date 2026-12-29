<!--
  Whom a server is for, in the dialogs that add, copy, import and export: one
  choice per line, in the same words everywhere. A project's name can be long,
  so these do not stand side by side.
-->
<script lang="ts">
  import { Label, RadioGroup, RadioGroupItem } from "@/design-system";
  import { choiceWords } from "@/components/levels";

  const levels = ["user", "project", "local"] as const;
  type Level = (typeof levels)[number];

  interface Props {
    label: string;
    value: Level;
    /** The project's name, or null when none is chosen. */
    project: string | null;
    /** The levels of a project cannot be chosen without one. */
    withoutProject?: boolean;
    onchange: (level: Level) => void;
  }

  let { label, value, project, withoutProject = false, onchange }: Props = $props();

  const id = $props.id();
</script>

<div class="flex flex-col gap-1.5">
  <span class="text-fg text-sm font-medium" id={`${id}-label`}>{label}</span>
  <RadioGroup {value} onValueChange={(next) => onchange(next as Level)} aria-labelledby={`${id}-label`} class="gap-0">
    {#each levels as level (level)}
      <div class="min-h-control-sm flex items-center gap-2.5">
        <RadioGroupItem value={level} id={`${id}-${level}`} disabled={level !== "user" && withoutProject} />
        <Label for={`${id}-${level}`} class="min-w-0 flex-1 font-normal wrap-anywhere">{choiceWords(level, project)}</Label>
      </div>
    {/each}
  </RadioGroup>
</div>
