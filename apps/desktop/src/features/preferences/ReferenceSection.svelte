<script lang="ts">
  import { toast } from "svelte-sonner";
  import { Button, Notice, Row, Section, Switch } from "@/design-system";
  import { dateTime } from "@/lib/format";
  import { BackendError, backend } from "@/lib/ipc";
  import { refreshAll, useCommand } from "@/lib/query";

  const status = useCommand("reference_status", () => null);

  let busy = $state(false);
  let problem = $state<{ message: string; detail?: string | null } | null>(null);

  async function run(work: () => Promise<unknown>) {
    busy = true;
    problem = null;
    try {
      await work();
    } catch (error) {
      problem = error instanceof BackendError ? { message: error.message, detail: error.detail } : { message: "That did not work." };
    } finally {
      busy = false;
      await refreshAll();
    }
  }

  const allow = (on: boolean) => run(() => backend.call("prefs_set", { key: "reference.download", value: on }));
  const update = () =>
    run(async () => {
      await backend.call("reference_update");
      toast.success("Reference information updated");
    });
</script>

<Section title="Reference information" description="What the app knows about Claude Code's settings and options beyond what your installed version says itself.">
  <Row
    title="Allow downloading newer information"
    description="Off unless you turn it on. Nothing is downloaded until you press Update, and nothing about you or your setup is sent."
  >
    {#snippet control()}
      <Switch aria-label="Allow downloading newer information" checked={status.data?.allowed ?? false} disabled={busy || !status.data} onCheckedChange={allow} />
    {/snippet}
  </Row>
  {#if status.data}
    <Row
      title={status.data.downloaded ? "Using a downloaded copy" : "Using the copy that came with the app"}
      description={`Read on ${dateTime(status.data.readAt)}. Turning downloading off goes back to the app's own copy.`}
    >
      {#snippet control()}
        <Button variant="outline" size="sm" disabled={busy || !status.data?.allowed} onclick={update}>{busy ? "Working…" : "Update"}</Button>
      {/snippet}
    </Row>
    <details class="text-fg-muted px-4 py-2 text-xs">
      <summary>Addresses it downloads from</summary>
      <ul class="mt-1 flex flex-col gap-0.5 font-mono break-all">
        {#each status.data.addresses as address (address)}<li>{address}</li>{/each}
      </ul>
    </details>
  {/if}
  {#if problem}
    <div class="p-4"><Notice tone="warning" title={problem.message}>{problem.detail ?? "Try again later."}</Notice></div>
  {/if}
</Section>
