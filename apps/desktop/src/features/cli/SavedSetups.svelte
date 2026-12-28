<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import { tick } from "svelte";
  import { Button, Chip, Input, Row, RowMenu, Section } from "@/design-system";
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
  // The box for a name is shown when it is asked for.
  let naming = $state(false);
  let nameBox = $state<HTMLInputElement | null>(null);
  let start = $state<HTMLElement | null>(null);

  async function ask() {
    naming = true;
    await tick();
    nameBox?.focus();
  }
  async function done() {
    naming = false;
    name = "";
    problem = "";
    await tick();
    start?.focus();
  }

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
    if (await store(withSetup(setups, { ...current, name: name.trim() }))) await done();
  }
</script>

{#snippet startButton()}
  <Button bind:ref={start} variant="outline" size="sm" aria-label="Save these choices" onclick={() => void ask()}>Save</Button>
{/snippet}
{#snippet form()}
  <div class="flex flex-col gap-2">
    <form class="flex flex-wrap items-center gap-2" onsubmit={save}>
      <Input
        bind:ref={nameBox}
        bind:value={name}
        maxlength={80}
        placeholder="Name for these choices"
        aria-label="Name for these choices"
        class="min-w-40 flex-1"
        onkeydown={(event: KeyboardEvent) => {
          if (event.key !== "Escape") return;
          event.preventDefault();
          void done();
        }}
      />
      <Button type="submit" variant="outline" disabled={name.trim() === ""}>Save</Button>
      <Button type="button" variant="ghost" onclick={() => void done()}>Cancel</Button>
    </form>
    {#if problem}
      <p role="alert"><Chip tone="warning" class="items-baseline whitespace-normal"><span class="min-w-0 wrap-anywhere">{problem}</span></Chip></p>
    {/if}
  </div>
{/snippet}

<Section title={setups.length > 0 ? "Saved commands" : undefined} count={setups.length || undefined}>
  {#each setups as setup (setup.name)}
    <Row title={setup.name} code={`claude ${setup.command}`.trim()}>
      {#snippet control()}
        <Button variant="outline" size="sm" aria-label={`Use ${setup.name}`} onclick={() => onuse(setup)}>Use</Button>
      {/snippet}
      {#snippet menu()}
        <RowMenu
          label={`More for ${setup.name}`}
          items={[{ label: "Delete", icon: Trash2, danger: true, onselect: () => void store(setups.filter((item) => item.name !== setup.name)) }]}
        />
      {/snippet}
    </Row>
  {/each}
  <Row
    class="[&>[data-row-below]]:border-t-0 [&>[data-row-below]]:pt-0"
    title="Save these choices"
    description="Keep them under a name and bring them back later. Passwords and keys are never saved."
    control={naming ? undefined : startButton}
    below={naming ? form : undefined}
  />
</Section>
