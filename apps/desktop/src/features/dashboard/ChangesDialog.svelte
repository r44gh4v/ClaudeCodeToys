<script lang="ts">
  import { Button, Chip, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/design-system";
  import type { RegistryChangeNotice } from "@/lib/ipc";
  import { router } from "@/navigation/router.svelte";
  import { changeLink, changeTitle, grouped, kindLabels } from "./changes";

  interface Props {
    notice: RegistryChangeNotice | null;
    onclose: () => void;
    onread: (id: string) => void;
  }
  let { notice, onclose, onread }: Props = $props();
</script>

<Dialog open={notice !== null} onOpenChange={(open) => !open && onclose()}>
  <DialogContent class="sm:max-w-lg">
    {#if notice}
      <DialogHeader>
        <DialogTitle>What changed</DialogTitle>
        <DialogDescription>{changeTitle(notice.diff)}.</DialogDescription>
      </DialogHeader>
      <!-- Focusable so that the list can be scrolled with the keyboard. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="flex max-h-[50vh] flex-col gap-4 overflow-y-auto" role="region" aria-label="Changes" tabindex="0">
        {#each grouped(notice.diff.changes) as group (group.heading)}
          <section class="flex flex-col gap-1">
            <h3 class="text-fg font-medium">{group.heading}</h3>
            <ul class="flex flex-col gap-1">
              {#each group.changes as change (change.id)}
                {const link = $derived(changeLink(change))}
                <li class="flex items-center gap-2">
                  <Chip>{kindLabels[change.kind]}</Chip>
                  {#if link}
                    <a
                      class="text-brand-fg min-w-0 font-mono text-xs break-all hover:underline"
                      href={router.href(link.page, link.query)}
                      onclick={onclose}>{change.name}</a
                    >
                  {:else}
                    <span class="text-fg min-w-0 font-mono text-xs break-all">{change.name}</span>
                  {/if}
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
      <DialogFooter>
        <Button variant="outline" onclick={onclose}>Close</Button>
        <Button onclick={() => (onread(notice.id), onclose())}>Mark as read</Button>
      </DialogFooter>
    {/if}
  </DialogContent>
</Dialog>
