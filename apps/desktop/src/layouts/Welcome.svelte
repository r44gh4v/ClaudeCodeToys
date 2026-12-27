<!--
  The first thing a new user sees. In a few seconds it has to say what the
  app is, what it found on this computer, and why it is safe to try. It
  leads with the one fact that is about them: whether Claude Code was found.
-->
<script lang="ts">
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import Eye from "@lucide/svelte/icons/eye";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import SearchCheck from "@lucide/svelte/icons/search-check";
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/design-system";
  import { router } from "@/navigation/router.svelte";
  import { useEnvironmentStatus, useEnvironments } from "@/stores/context.svelte";
  import { welcome } from "@/stores/welcome.svelte";

  const status = useEnvironmentStatus();
  const environments = useEnvironments();

  const active = $derived(status.data?.installations.find((installation) => installation.active) ?? status.data?.installations[0]);
  const elsewhere = $derived((environments.data ?? []).filter((environment) => environment.kind === "wsl").length);

  const promises = [
    { icon: Eye, title: "Risky changes are shown first", text: "A change that weakens protection shows exactly what will change and asks. Others save at once, with Undo." },
    { icon: Undo2, title: "Changes can be undone", text: "Each change to a configuration file is kept in History with the file as it was before." },
    { icon: HardDrive, title: "Nothing leaves this computer", text: "No account and no tracking. The app makes no connections of its own unless you turn on downloading reference information and press Update." },
  ];

  // Enter should do the helpful thing, so focus starts on the main button.
  let primary = $state<HTMLElement | null>(null);

  function go(path: string) {
    welcome.dismiss();
    router.navigate(path);
  }
</script>

<Dialog
  open={welcome.open}
  onOpenChange={(open) => {
    if (!open) welcome.dismiss();
  }}
>
  <DialogContent
    class="flex max-h-[90vh] flex-col gap-5 sm:max-w-[34rem]"
    onOpenAutoFocus={(event) => {
      if (primary) {
        event.preventDefault();
        primary.focus();
      }
    }}
  >
    <DialogHeader>
      <DialogTitle class="text-xl">Welcome to ClaudeCodeToys</DialogTitle>
      <DialogDescription>A place to see and change how Claude Code is set up, without editing files by hand.</DialogDescription>
    </DialogHeader>

    <div class="flex min-h-0 flex-col gap-5 overflow-y-auto">
      <!-- What was found here: the one part of this screen that is about this computer. -->
      <section class="bg-sunken rounded-surface px-4 py-3.5" aria-live="polite">
        {#if status.isPending}
          <p class="text-fg-muted">Looking for Claude Code on this computer…</p>
        {:else if status.error}
          <p class="text-fg font-medium">Claude Code could not be checked just now</p>
          <p class="text-fg-muted mt-0.5">You can still look around. The Overview page will try again.</p>
        {:else if active}
          <p class="text-fg flex items-center gap-2 font-medium">
            <CircleCheck class="text-success size-4 shrink-0" aria-hidden="true" />
            Claude Code {active.version ?? ""} is installed on this computer
          </p>
          <p class="text-fg-muted mt-1 font-mono text-xs break-all">{active.path}</p>
          {#if elsewhere > 0}
            <p class="text-fg-muted mt-1.5 text-xs">
              {elsewhere === 1 ? "A Linux environment (WSL) was found too." : `${elsewhere} Linux environments (WSL) were found too.`} You can switch between them at the top of the window.
            </p>
          {/if}
        {:else}
          <p class="text-fg font-medium">Claude Code was not found on this computer</p>
          <p class="text-fg-muted mt-0.5">You can still look around. The Environments page shows where it was looked for and how to install it.</p>
        {/if}
      </section>

      <ul class="flex flex-col gap-3.5">
        {#each promises as promise (promise.title)}
          <li class="flex items-start gap-3">
            <promise.icon class="text-brand mt-0.5 size-4 shrink-0" aria-hidden="true" />
            <div>
              <div class="text-fg font-medium">{promise.title}</div>
              <div class="text-fg-muted">{promise.text}</div>
            </div>
          </li>
        {/each}
      </ul>

      <p class="text-fg-subtle text-xs">ClaudeCodeToys is an independent project. It is not made, endorsed or supported by Anthropic. Claude and Claude Code are Anthropic's names.</p>
    </div>

    <DialogFooter>
      <Button variant="ghost" onclick={() => welcome.dismiss()}>Look around</Button>
      {#if !status.isPending && !status.error && !active}
        <Button bind:ref={primary} onclick={() => go("environments")}>How to install Claude Code</Button>
      {:else}
        <Button bind:ref={primary} onclick={() => go("diagnostics")}><SearchCheck /> Check my setup</Button>
      {/if}
    </DialogFooter>
  </DialogContent>
</Dialog>
