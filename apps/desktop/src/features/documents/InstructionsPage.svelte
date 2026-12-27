<script lang="ts">
  import DocumentsView, { type KindLabels } from "./DocumentsView.svelte";

  const labels: KindLabels = {
    memory: { noun: "instruction file", plural: "Instruction files", hint: "CLAUDE.md files hold the standing instructions Claude reads at the start of every session." },
    rule: { noun: "rule", plural: "Rules", hint: "Rules are small instruction files. With a paths list they load only for matching files." },
  };
</script>

<DocumentsView
  title="Instructions"
  description="The standing instructions Claude reads: CLAUDE.md files, rules, and the notes Claude Code keeps about a project."
  kinds={["memory", "rule"]}
  {labels}
/>
