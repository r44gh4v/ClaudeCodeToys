<!--
  A profile's settings as a form, and a search for adding one. Everything
  offered comes from the registry.
-->
<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { ErrorState, Input, LoadingRows } from "@/design-system";
  import type { JsonValue, ProfileFinding } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { drafts } from "@/stores/drafts.svelte";
  import { session } from "@/stores/session.svelte";
  import ProfileSettingRow from "./ProfileSettingRow.svelte";
  import { type ProfileRow, type Settings, catalogue, findSettings, findingsAt, firstValue, onceEach, profileRows, withValue } from "./model";

  interface Props {
    settings: Settings;
    findings?: readonly ProfileFinding[];
    /** Set to show the form as it is, with nothing to change. */
    onchange?: (settings: Settings) => void;
    /** Starts the draft keys of the values being typed. */
    draftPrefix: string;
    /** Text and number settings with nothing in their box, by name. */
    unfilled?: SvelteSet<string>;
  }

  let { settings, findings = [], onchange, draftPrefix, unfilled = new SvelteSet<string>() }: Props = $props();

  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting", "env-var"] }), { staleTime: 5 * 60_000 });
  const known = $derived(catalogue(registry.data?.entries ?? []));
  const variables = $derived((registry.data?.entries ?? []).filter((entry) => entry.kind === "env-var").map((entry) => ({ name: entry.name, description: entry.description })));
  const rows = $derived(profileRows(settings, known));

  let search = $state("");
  const found = $derived(findSettings(known, settings, search));
  const SHOWN = 20;

  // A finding no row covers is still said: it may be what stops the save.
  const elsewhere = $derived(onceEach(findings.filter((finding) => !rows.some((row) => findingsAt([finding], row.path).length > 0))));

  // Adding and taking out remove the button that was pressed, so the focus is
  // put somewhere that says what happened, and it is announced.
  let list = $state<HTMLDivElement | null>(null);
  let searchBox = $state<HTMLInputElement | null>(null);
  let announcement = $state("");

  const rowElement = (id: string) => [...(list?.querySelectorAll<HTMLElement>("[data-row]") ?? [])].find((element) => element.dataset.row === id);

  function change(row: ProfileRow, value: JsonValue | undefined) {
    unfilled.delete(row.key);
    onchange?.(withValue(settings, row.path, value));
  }

  function empty(row: ProfileRow) {
    unfilled.add(row.key);
    onchange?.(withValue(settings, row.path, ""));
  }

  async function remove(row: ProfileRow) {
    const index = rows.findIndex((other) => other.id === row.id);
    drafts.delete(draftPrefix + row.id);
    change(row, undefined);
    announcement = `${row.title} taken out of the profile.`;
    await tick();
    const next = rows[index];
    ((next && rowElement(next.id)) ?? searchBox)?.focus();
  }

  async function add(path: string[], key: string, title: string) {
    const value = firstValue(known.listed.get(key)?.entry ?? null);
    if (value === "") unfilled.add(key);
    search = "";
    onchange?.(withValue(settings, path, value));
    announcement = `${title} added to the profile.`;
    await tick();
    const row = rowElement(JSON.stringify(path));
    // Its own control, to carry on from; never the button that would take it out again.
    const control = row?.querySelector<HTMLElement>("input:not(:disabled), textarea:not(:disabled), button:not(:disabled):not([data-take-out])");
    (control ?? row ?? searchBox)?.focus();
  }
</script>

{#if registry.isPending}
  <LoadingRows rows={3} label="Loading settings" />
{:else if registry.error}
  <ErrorState message={registry.error.message} detail={registry.error.detail} onretry={() => registry.refetch()} />
{:else}
  <div bind:this={list} class="flex flex-col gap-3">
    {#if rows.length === 0}
      <p class="text-fg-muted">This profile sets nothing yet.</p>
    {:else}
      <div class="bg-surface rounded-surface divide-line-subtle shadow-raised divide-y border-[length:var(--border-w)]">
        {#each rows as row (row.id)}
          <ProfileSettingRow
            {row}
            editable={onchange !== undefined}
            findings={findingsAt(findings, row.path)}
            unfilled={unfilled.has(row.key) && row.value === ""}
            draftKey={draftPrefix + row.id}
            suggestions={row.key === "env" ? variables : undefined}
            onchange={(value) => change(row, value)}
            onempty={() => empty(row)}
            onremove={() => void remove(row)}
          />
        {/each}
      </div>
    {/if}

    {#each elsewhere as finding (`${finding.code} ${finding.message}`)}
      <p class="text-danger-fg text-xs" role="alert">{finding.message}</p>
    {/each}

    {#if onchange}
      <div class="flex flex-col gap-1.5">
        <div class="relative">
          <Search class="text-fg-subtle pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2" />
          <Input type="search" bind:ref={searchBox} bind:value={search} placeholder="Add a setting: search by name, what it does or its group" aria-label="Add a setting" class="pl-8" />
        </div>
        {#if search.trim()}
          <ul aria-label="Settings that can be added" class="bg-surface rounded-control divide-line-subtle flex max-h-80 flex-col divide-y overflow-auto border">
            {#each found.slice(0, SHOWN) as item (item.key)}
              <li>
                <button type="button" class="hover:bg-hover w-full px-3 py-2 text-left" onclick={() => void add(item.path, item.key, item.title)}>
                  <span class="text-fg flex flex-wrap items-baseline gap-x-2">
                    <span class="font-medium">{item.title}</span>
                    <code class="text-fg-muted text-xs">{item.key}</code>
                    <span class="text-fg-muted text-xs">{item.category}</span>
                  </span>
                  {#if item.description}<span class="text-fg-muted line-clamp-2 block text-xs">{item.description}</span>{/if}
                </button>
              </li>
            {:else}
              <li class="text-fg-muted px-3 py-2 text-xs">No setting that can be added matches. The JSON view can hold any key.</li>
            {/each}
          </ul>
          {#if found.length > SHOWN}<p class="text-fg-muted text-xs">{found.length - SHOWN} more. Type more to narrow the list.</p>{/if}
        {/if}
      </div>
    {/if}
    <p class="sr-only" aria-live="polite">{announcement}</p>
  </div>
{/if}
