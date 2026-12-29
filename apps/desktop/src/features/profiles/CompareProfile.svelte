<!--
  A profile beside another one, or beside what a settings file has now. The
  values come from the backend with credentials masked.
-->
<script lang="ts">
  import { modeWord } from "@/components/value/describe";
  import { Chip, ErrorState, Label, LoadingRows, Row, Select, SelectContent, SelectItem, SelectTrigger } from "@/design-system";
  import type { ConfigScope, Profile } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";
  import { catalogue, comparedLines, settingTitle } from "./model";

  interface Props {
    profile: Profile;
    profiles: readonly Profile[];
    scope: ConfigScope;
    projectRoot: string | null;
    /** What the settings file of this level is called. */
    fileLabel: string;
  }
  let { profile, profiles, scope, projectRoot, fileLabel }: Props = $props();

  const FILE = "file";
  let against = $state(FILE);
  let open = $state(false);
  const others = $derived(profiles.filter((other) => other.id !== profile.id));
  const other = $derived(others.find((item) => item.id === against) ?? null);
  const registry = useCommand("registry_get", () => ({ environment: session.environment, kinds: ["setting", "env-var"] }), { enabled: () => open, staleTime: 5 * 60_000 });
  const known = $derived(catalogue(registry.data?.entries ?? []));

  const compared = useCommand(
    "profiles_compare",
    () => ({ id: profile.id, otherId: other?.id ?? null, environment: session.environment, projectRoot, scope }),
    { enabled: () => open, staleTime: 0 },
  );
  const rows = $derived(compared.data ?? []);
  const differing = $derived(rows.filter((row) => row.differs).length);
</script>

<section class="bg-surface rounded-surface shadow-control border-[length:var(--border-w)]" aria-label="Compare" data-rows>
  <Row title="Compare" description="How it differs from a settings file or from another profile." bind:open>
    {#snippet details()}
      <div class="flex flex-col gap-3">
        <div class="flex flex-wrap items-center gap-2">
          <Label for="compare-with">Compare with</Label>
          <Select type="single" value={other?.id ?? FILE} onValueChange={(value) => (against = value)}>
            <SelectTrigger id="compare-with" class="w-64 max-w-full">{other?.name ?? fileLabel}</SelectTrigger>
            <SelectContent>
              <SelectItem value={FILE} label={fileLabel}>{fileLabel}</SelectItem>
              {#each others as item (item.id)}
                <SelectItem value={item.id} label={item.name}>{item.name}</SelectItem>
              {/each}
            </SelectContent>
          </Select>
        </div>
        {#if compared.isPending || registry.isPending}
          <LoadingRows rows={2} label="Comparing" />
        {:else if compared.error}
          <ErrorState message={compared.error.message} detail={compared.error.detail} onretry={() => compared.refetch()} />
        {:else}
          <p class="text-fg-muted text-xs" role="status">
            {#if other}
              {differing === 0 ? "Both set the same values." : `${differing} of ${rows.length} settings differ.`}
            {:else}
              {differing === 0 ? "Applying this profile would change nothing here." : `Applying this profile would change ${differing} of its ${rows.length} settings.`}
            {/if}
          </p>
          <div class="overflow-x-auto">
            <table class="w-full text-left text-xs">
              <thead class="text-fg-muted">
                <tr>
                  <th class="py-1.5 pr-4 font-medium">Setting</th>
                  <th class="py-1.5 pr-4 font-medium">{profile.name}</th>
                  <th class="py-1.5 pr-4 font-medium">{other?.name ?? fileLabel}</th>
                  <th class="py-1.5 font-medium">Result</th>
                </tr>
              </thead>
              <tbody class="divide-line-subtle divide-y">
                {#each rows as row (row.setting)}
                  <tr class="align-top">
                    <th scope="row" class="py-1.5 pr-4 font-normal">
                      <span class="text-fg block">{settingTitle(known, row.setting)}</span>
                      <code class="text-fg-subtle block font-mono wrap-anywhere">{row.setting}</code>
                    </th>
                    {#each [row.left, row.right] as side, place (place)}
                      <td class="py-1.5 pr-4 font-mono wrap-anywhere">
                        {#each comparedLines(side) as line, index (index)}
                          <!-- A starting mode in its plain name, with the value the file holds under it. -->
                          {#if row.setting === "permissions.defaultMode" && modeWord(line) !== line}
                            <span class="block font-sans">{modeWord(line)}</span>
                            <code class="text-fg-subtle block">{line}</code>
                          {:else}
                            <span class="block">{line}</span>
                          {/if}
                        {/each}
                      </td>
                    {/each}
                    <td class="py-1.5"><Chip tone={row.differs ? "warning" : "neutral"}>{row.differs ? "Differs" : "Same"}</Chip></td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>
    {/snippet}
  </Row>
</section>
