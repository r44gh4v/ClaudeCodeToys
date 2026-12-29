<!--
  Names and values, one per line: what a row's details hold. Write the pairs
  as `dt` and `dd`.

    <DetailList>
      <dt>Status</dt><dd><Chip tone="success">Connected</Chip></dd>
      <dt>Command</dt><dd><code>npx</code></dd>
      {#snippet actions()}
        <Button variant="outline" size="sm">Edit</Button>
        <Button variant="ghost" size="sm" class="text-danger-fg ml-auto">Remove</Button>
      {/snippet}
    </DetailList>

  `compact` is the short form for a few facts: a narrow column of names and
  no lines. `actions` are the buttons under the list; give the one that
  removes something `ml-auto`, so that it stands apart. In a narrow place each
  value goes under its name. (`KeyValueList` is the editor of a map.)
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    compact?: boolean;
    actions?: Snippet;
    children: Snippet;
  }

  let { compact = false, actions, children }: Props = $props();
</script>

<div class="@container/details">
  <dl data-detail-list={compact ? "facts" : ""}>{@render children()}</dl>
  {#if actions}<div class="flex flex-wrap items-center gap-2 pt-3" data-detail-actions>{@render actions()}</div>{/if}
</div>
