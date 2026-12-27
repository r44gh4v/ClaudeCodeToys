<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import { Button, Input, Notice, Row, Section } from "@/design-system";
  import { backend } from "@/lib/ipc";
  import { refresh, useCommand } from "@/lib/query";
  import { type Setup, SETUPS_KEY, readSetups, withSetup } from "./setups";

  interface Props {
    /** What is on screen now, to be saved under a name. */
    current: Omit<Setup, "name">;
    onuse: (setup: Setup) => void;
  }
  let { current, onuse }: Props = $props();

  const prefs = useCommand("prefs_all", () => null);
  const setups = $derived(readSetups(prefs.data?.find((pref) => pref.key === SETUPS_KEY)?.value));

  let name = $state("");
  let problem = $state("");

  async function store(next: Setup[]): Promise<boolean> {
    problem = "";
    try {
      await backend.call("prefs_set", { key: SETUPS_KEY, value: $state.snapshot(next) as never });
      await refresh("prefs_all");
      return true;
    } catch (error) {
      problem = error instanceof Error ? error.message : "That could not be saved.";
      return false;
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (await store(withSetup(setups, { ...current, name: name.trim() }))) name = "";
  }
</script>

<Section title="Saved commands" description="Keep the choices above under a name and bring them back later. Passwords and keys are never saved.">
  {#each setups as setup (setup.name)}
    <Row title={setup.name} description={`claude ${setup.command}`.trim()}>
      {#snippet control()}
        <Button variant="outline" size="sm" aria-label={`Use ${setup.name}`} onclick={() => onuse(setup)}>Use</Button>
        <Button variant="ghost" size="sm" aria-label={`Delete ${setup.name}`} onclick={() => store(setups.filter((item) => item.name !== setup.name))}>
          <Trash2 />
        </Button>
      {/snippet}
    </Row>
  {/each}
  <form class="flex items-center gap-2 p-3" onsubmit={save}>
    <Input bind:value={name} maxlength={80} placeholder="Name for these choices" aria-label="Name for these choices" />
    <Button type="submit" variant="outline" disabled={name.trim() === ""}>Save</Button>
  </form>
  {#if problem}
    <div class="px-3 pb-3"><Notice tone="warning">{problem}</Notice></div>
  {/if}
</Section>
