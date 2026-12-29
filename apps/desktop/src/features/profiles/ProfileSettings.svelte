<!--
  A profile's settings as a form, and a search for adding one. Everything
  offered comes from the registry.
-->
<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { useAnswerStyles } from "@/components/settings/answerStyles.svelte";
  import { Card, Chip, CodeText, ErrorState, Input, LoadingRows } from "@/design-system";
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
  const styles = useAnswerStyles();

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

  const rowElement = (id: string) => [...(list?.querySelectorAll<HTMLElement>("[data-profile-row]") ?? [])].find((element) => element.dataset.profileRow === id);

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
    const control = row?.querySelector<HTMLElement>("input:not(:disabled), textarea:not(:disabled), button:not(:disabled):not([data-row-title]):not([data-row-menu])");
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
      <Card class="text-fg-muted">This profile sets nothing yet.</Card>
    {:else}
      <div class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" data-rows>
        {#each rows as row (row.id)}
          <ProfileSettingRow
            {row}
            editable={onchange !== undefined}
            findings={findingsAt(findings, row.path)}
            unfilled={unfilled.has(row.key) && row.value === ""}
            draftKey={draftPrefix + row.id}
            suggestions={row.key === "env" ? variables : row.key === "outputStyle" ? styles.found : undefined}
            onchange={(value) => change(row, value)}
            onempty={() => empty(row)}
            onremove={() => void remove(row)}
          />
        {/each}
      </div>
    {/if}

    {#each elsewhere as finding (`${finding.code} ${finding.message}`)}
      <p class="px-row-x" role="alert">
        <Chip tone="danger" class="items-baseline whitespace-normal"><span class="min-w-0 wrap-anywhere"><CodeText text={finding.message} /></span></Chip>
      </p>
    {/each}

    {#if onchange}
      <div class="flex flex-col gap-2">
        <div class="relative">
          <Search class="text-fg-icon size-icon-sm pointer-events-none absolute top-1/2 left-3 -translate-y-1/2" aria-hidden="true" />
          <Input type="search" bind:ref={searchBox} bind:value={search} placeholder="Add a setting: search by name, what it does or its group" aria-label="Add a setting" class="bg-surface pl-9" />
        </div>
        {#if search.trim()}
          <!-- The page scrolls, not the list: no result is cut through. -->
          <ul aria-label="Settings that can be added" class="bg-surface rounded-surface shadow-control flex flex-col border-[length:var(--border-w)]" data-rows>
            {#each found.slice(0, SHOWN) as item (item.key)}
              <li>
                <button type="button" class="hover:bg-hover px-row-x w-full py-3 text-left -outline-offset-2" onclick={() => void add(item.path, item.key, item.title)}>
                  <span class="text-fg flex flex-wrap items-baseline gap-x-2">
                    <span class="font-medium">{item.title}</span>
                    <span class="text-fg-muted text-xs">{item.category}</span>
                  </span>
                  <code class="text-fg-subtle mt-0.75 block text-xs break-all">{item.key}</code>
                  {#if item.description}<span class="text-fg-muted mt-0.75 line-clamp-2 block text-xs"><CodeText text={item.description} /></span>{/if}
                </button>
              </li>
            {:else}
              <li class="text-fg-muted px-row-x py-3 text-xs">No setting that can be added matches. The JSON view can hold any key.</li>
            {/each}
          </ul>
          {#if found.length > SHOWN}<p class="text-fg-muted px-row-x text-xs">{found.length - SHOWN} more. Type more to narrow the list.</p>{/if}
        {/if}
      </div>
    {/if}
    <p class="sr-only" aria-live="polite">{announcement}</p>
  </div>
{/if}
