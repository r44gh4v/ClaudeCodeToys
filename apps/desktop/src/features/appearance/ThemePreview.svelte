<!--
  A small picture of the interface drawn with the token values being edited,
  so a change shows before it is saved. The values are set on this element
  only, through the style API, which cannot carry anything but a value.
-->
<script lang="ts">
  import { Chip } from "@/design-system";
  import type { ThemeMode } from "@/lib/ipc";
  import { isSafeValue } from "@/themes/user.svelte";

  interface Props {
    tokens: Readonly<Record<string, string>>;
    mode: ThemeMode;
  }

  let { tokens, mode }: Props = $props();
  let frame = $state<HTMLElement | null>(null);

  $effect(() => {
    if (!frame) return;
    const shown: string[] = [];
    for (const [name, value] of Object.entries(tokens)) {
      if (!name.startsWith("--") || !isSafeValue(value.trim())) continue;
      frame.style.setProperty(name, value.trim());
      shown.push(name);
    }
    for (let index = frame.style.length - 1; index >= 0; index--) {
      const name = frame.style.item(index);
      if (name.startsWith("--") && !shown.includes(name)) frame.style.removeProperty(name);
    }
  });
</script>

<div
  bind:this={frame}
  data-mode={mode}
  aria-hidden="true"
  class="bg-app text-fg rounded-surface border-line flex overflow-hidden border-[length:var(--border-w)] font-sans text-sm"
>
  <div class="bg-sidebar border-line-subtle flex w-28 shrink-0 flex-col gap-1 border-r p-2.5">
    <span class="bg-brand mb-2 h-2 w-8 rounded-xs"></span>
    <span class="bg-selected text-fg rounded-control px-2 py-1 font-medium">Settings</span>
    <span class="text-fg-muted rounded-control px-2 py-1">Skills</span>
    <span class="bg-hover text-fg rounded-control px-2 py-1">Hooks</span>
    <span class="text-fg-muted rounded-control px-2 py-1">History</span>
  </div>
  <div class="flex min-w-0 flex-1 flex-col gap-3 p-3.5">
    <span class="font-display text-fg text-lg leading-tight">Settings</span>
    <div class="bg-surface rounded-surface shadow-raised border-line flex flex-col gap-2 border-[length:var(--border-w)] p-3">
      <span class="text-fg font-medium">Model</span>
      <span class="text-fg-muted text-xs">Quieter text explains what a setting does.</span>
      <span class="text-fg-subtle text-xs">The quietest text adds a detail.</span>
      <span class="text-brand-fg text-xs font-medium">Accent text, such as a link</span>
      <div class="mt-1 flex flex-wrap items-center gap-2">
        <span class="bg-brand text-on-brand rounded-control px-3 py-1 font-medium">Save</span>
        <span class="border-line-strong text-fg rounded-control border-[length:var(--border-w)] px-3 py-1">Cancel</span>
        <span class="bg-sunken text-fg rounded-control px-2 py-1 font-mono text-xs">--model</span>
      </div>
      <div class="flex flex-wrap gap-1.5">
        <Chip tone="success">Saved</Chip>
        <Chip tone="warning">Check this</Chip>
        <Chip tone="danger">Risky</Chip>
        <Chip tone="info">New</Chip>
      </div>
      <div class="flex flex-wrap gap-1.5">
        <Chip class="text-scope-user">User</Chip>
        <Chip class="text-scope-project">Project</Chip>
        <Chip class="text-scope-local">Local</Chip>
        <Chip class="text-scope-managed">Managed</Chip>
      </div>
    </div>
    <div class="bg-raised shadow-floating rounded-overlay border-line-subtle flex flex-col gap-0.5 self-start border p-1.5">
      <span class="text-fg rounded-control bg-hover px-2 py-1">A menu item</span>
      <span class="text-fg rounded-control px-2 py-1">Another item</span>
    </div>
  </div>
</div>
