<script lang="ts">
  import DocumentsView, { type KindLabels } from "./DocumentsView.svelte";

  const labels: KindLabels = {
    agent: { noun: "agent", plural: "Agents", hint: "An agent is a helper with its own instructions, tools and model that Claude can hand work to." },
  };
</script>

<DocumentsView
  title="Agents"
  description="Helpers Claude can hand work to, each with its own instructions."
  kinds={["agent"]}
  {labels}
/>
