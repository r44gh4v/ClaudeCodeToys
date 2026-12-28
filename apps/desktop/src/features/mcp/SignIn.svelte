<!--
  The command that signs in to a server, ready to copy. The app does not run
  it: it opens a browser, may ask for an answer in the terminal, and prints a
  sign-in address that must not end up in a log.
-->
<script lang="ts">
  import { CopyButton } from "@/design-system";
  import { showHidden } from "@/lib/hidden";
  import type { EnvironmentInfo } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { session } from "@/stores/session.svelte";

  interface Props {
    name: string;
    /** The project folder the server is only known in. */
    folder: string | null;
    environment: EnvironmentInfo | undefined;
  }

  let { name, folder, environment }: Props = $props();

  // The backend quotes the name for the shell it is typed into, and keeps one
  // that starts with a hyphen from being read as an option.
  const composed = useCommand("cli_compose", () => ({
    environment: environment?.id ?? session.environment,
    commandPath: ["mcp", "login"],
    selections: [],
    positionals: [name],
    shell: environment?.os === "windows" ? ("powershell" as const) : ("posix" as const),
  }));
</script>

<div class="mt-2 flex w-full flex-col gap-1">
  {#if composed.error}
    <p class="text-warning-fg text-xs">{composed.error.message}</p>
    <p class="text-fg-muted text-xs">You can also type /mcp in a Claude Code session.</p>
  {:else if composed.data}
    <p class="text-fg-muted text-xs">
      Run this in a terminal{environment?.wsl ? ` inside ${environment.wsl.name}` : ""}{folder ? ", in this folder" : ""}. Your browser opens to finish.
    </p>
    {#if folder}<code class="text-fg text-xs break-all">{showHidden(folder)}</code>{/if}
    <div class="bg-sunken rounded-control flex items-center gap-2 px-2 py-1">
      <code class="text-fg min-w-0 flex-1 text-xs break-all">{showHidden(composed.data.commandLine)}</code>
      <CopyButton text={composed.data.commandLine} ariaLabel={`Copy the sign-in command for ${name}`} />
    </div>
  {:else}
    <p class="text-fg-muted text-xs">Preparing the sign-in command…</p>
  {/if}
</div>
