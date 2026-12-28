<!--
  How to install Claude Code, for someone who has never opened a terminal. The
  app never runs an installer itself: it would be running a script from the
  network with the user's rights, out of their sight.
-->
<script lang="ts">
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { toast } from "svelte-sonner";
  import { Button, CopyButton } from "@/design-system";
  import { type EnvironmentInfo, backend } from "@/lib/ipc";

  interface Props {
    env: EnvironmentInfo;
    /** Whether the check asked for below is running. */
    checking: boolean;
    oncheck: () => void;
  }

  let { env, checking, oncheck }: Props = $props();

  const SETUP_PAGE = "https://code.claude.com/docs/en/setup";

  const terminal = $derived.by(() => {
    if (env.wsl) return `Open the Start menu, type ${env.wsl.name} and press Enter. A Linux terminal opens.`;
    if (env.os === "windows") return "Press the Windows key, type PowerShell and press Enter.";
    if (env.os === "macos") return "Press Command and Space, type Terminal and press Return.";
    return "Open your terminal app, often called Terminal.";
  });

  const command = $derived(env.os === "windows" ? "irm https://claude.ai/install.ps1 | iex" : "curl -fsSL https://claude.ai/install.sh | bash");

  const other = $derived(
    env.os === "windows"
      ? { name: "WinGet", command: "winget install Anthropic.ClaudeCode" }
      : env.os === "macos"
        ? { name: "Homebrew", command: "brew install --cask claude-code" }
        : null,
  );

  function openSetupPage() {
    backend.call("open_external", { url: SETUP_PAGE }).catch(() => toast.error("The browser could not be opened.", { description: `The page is at ${SETUP_PAGE}` }));
  }
</script>

{#snippet copyable(text: string, label: string)}
  <div class="bg-sunken rounded-control mt-1.5 flex items-center gap-2 py-1 pr-1 pl-3">
    <code class="text-fg min-w-0 flex-1 text-xs break-all">{text}</code>
    <CopyButton {text} ariaLabel={label} />
  </div>
{/snippet}

<div class="flex flex-col gap-3">
  <ol class="text-fg-muted flex list-decimal flex-col gap-3 pl-5">
    <li><span class="text-fg font-medium">Open a terminal.</span> {terminal}</li>
    <li>
      <span class="text-fg font-medium">Paste this command and press Enter.</span> It is Anthropic's own installer.
      {@render copyable(command, "Copy the install command")}
      {#if other}
        <p class="mt-2 text-xs">Or, if you prefer {other.name}:</p>
        {@render copyable(other.command, `Copy the ${other.name} command`)}
      {:else}
        <p class="mt-2 text-xs">There are also packages for apt, dnf or apk, described on the setup page.</p>
      {/if}
      {#if env.os === "windows"}
        <p class="mt-2 text-xs">Git for Windows is recommended too. With it Claude Code can use Bash; without it, it uses PowerShell.</p>
      {/if}
    </li>
    <li>
      <span class="text-fg font-medium">Sign in.</span> When the installer has finished, open a new terminal, run <code class="text-fg">claude</code> and follow what it says.
      Claude Code needs a paid Claude plan or a Console account, or access through a cloud provider; the free plan does not include it.
      <p class="mt-2 text-xs">
        If the terminal says that <code class="text-fg">claude</code> is not found, the folder it was installed in is not on your PATH, the list of folders a terminal
        looks in. Press Check again: the Diagnostics page then says where it is, and the official setup page explains how to add the folder.
      </p>
    </li>
  </ol>
  <div class="flex flex-wrap gap-2">
    <Button variant="outline" size="sm" onclick={openSetupPage}>Official setup page <ExternalLink /></Button>
    <!-- Not disabled while it reads: that would take the keyboard off it. -->
    <Button variant="outline" size="sm" aria-disabled={checking} onclick={() => !checking && oncheck()}><RefreshCw class={checking ? "animate-spin" : ""} /> Check again</Button>
  </div>
</div>
