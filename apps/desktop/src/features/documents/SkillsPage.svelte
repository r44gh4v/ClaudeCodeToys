<script lang="ts">
  import DocumentsView, { type KindLabels } from "./DocumentsView.svelte";

  const labels: KindLabels = {
    skill: { noun: "skill", plural: "Skills", hint: "A skill is a folder with instructions Claude loads when a task calls for it, or when you type its name." },
    command: { noun: "command", plural: "Commands", hint: "A command is a saved prompt you run by typing its name after a slash." },
    "output-style": { noun: "output style", plural: "Output styles", hint: "An output style changes how Claude writes its answers." },
  };
</script>

<DocumentsView
  title="Skills and commands"
  description="Reusable instructions: skills Claude can pick up by itself, commands you run by name, and output styles."
  kinds={["skill", "command", "output-style"]}
  {labels}
/>
