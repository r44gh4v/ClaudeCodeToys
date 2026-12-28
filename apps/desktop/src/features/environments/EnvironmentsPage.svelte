<script lang="ts">
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { toast } from "svelte-sonner";
  import { Button, Chip, CopyButton, ErrorState, LoadingRows, Notice, Page, Row, Section } from "@/design-system";
  import AccountAndUpdates from "./AccountAndUpdates.svelte";
  import { BackendError, type EnvironmentInfo, type EnvironmentStatus, type InstallMethod, backend, toBackendError } from "@/lib/ipc";
  import { refresh } from "@/lib/query";
  import { useEnvironmentStatus, useEnvironments } from "@/stores/context.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { lookAgain } from "@/stores/look-again";
  import { session } from "@/stores/session.svelte";

  const environments = useEnvironments();
  // The one in use is also read through the shared query, which is renewed
  // when the window comes back.
  const current = useEnvironmentStatus();

  let looking = $state(false);
  async function lookEverywhere() {
    looking = true;
    let failed: BackendError | undefined;
    try {
      await lookAgain();
    } catch (error) {
      // What the one in use showed is no longer known to be current: its row
      // says why, with a way to try again.
      failed = toBackendError(error);
    } finally {
      looking = false;
    }
    const stopped = (environments.data ?? []).find((env) => env.id === session.environment && env.wsl && env.wsl.state !== "running");
    if (stopped?.wsl && !failed) toast.info(`Looked again. ${stopped.wsl.name} is stopped, so it was not started.`);
    statuses = {};
    failures = failed ? { [session.environment]: failed } : {};
    for (const env of environments.data ?? []) {
      if (failed && env.id === session.environment) continue;
      if (env.available && (!env.wsl || env.wsl.state === "running")) void check(env, true);
    }
  }

  // Status is checked per environment on request, because checking a
  // stopped WSL distribution starts it.
  let statuses = $state<Record<string, EnvironmentStatus>>({});
  let checking = $state<Record<string, boolean>>({});
  let failures = $state<Record<string, BackendError>>({});

  async function check(env: EnvironmentInfo, force: boolean) {
    checking = { ...checking, [env.id]: true };
    const { [env.id]: _cleared, ...rest } = failures;
    failures = rest;
    try {
      const status = await backend.call("environment_status", { environment: env.id, refresh: force });
      statuses = { ...statuses, [env.id]: status };
      await refresh("environments_list", "environment_status");
    } catch (error) {
      if (error instanceof BackendError) failures = { ...failures, [env.id]: error };
    } finally {
      checking = { ...checking, [env.id]: false };
    }
  }

  // The active environment, and any that are already running, are checked
  // straight away. Stopped distributions wait for the button.
  $effect(() => {
    for (const env of environments.data ?? []) {
      const safe = !env.wsl || env.wsl.state === "running" || env.id === session.environment;
      if (safe && env.available && !statuses[env.id] && !checking[env.id] && !failures[env.id]) void check(env, false);
    }
  });

  const methodLabel: Record<InstallMethod, string> = {
    native: "Native installer",
    npm: "npm",
    homebrew: "Homebrew",
    winget: "WinGet",
    system: "System package",
    unknown: "Unknown source",
  };

  function installHint(env: EnvironmentInfo): { command: string; note: string } {
    if (env.os === "windows") {
      return { command: "irm https://claude.ai/install.ps1 | iex", note: "Run in PowerShell. This is Anthropic's installer." };
    }
    return {
      command: "curl -fsSL https://claude.ai/install.sh | bash",
      note: env.wsl ? `Run inside ${env.wsl.name}. This is Anthropic's installer.` : "Run in a terminal. This is Anthropic's installer.",
    };
  }
</script>

<Page
  title="Environments"
  description="Each place Claude Code can be installed has its own executable, version and configuration. Windows and each WSL distribution are separate."
>
  {#snippet actions()}
    <Button variant="ghost" size="sm" disabled={looking} onclick={lookEverywhere}>
      <RefreshCw class={looking ? "animate-spin" : ""} />
      Look again
    </Button>
  {/snippet}
  {#if environments.isPending}
    <LoadingRows rows={3} label="Looking for environments" />
  {:else if environments.error}
    <ErrorState message={environments.error.message} detail={environments.error.detail} onretry={() => environments.refetch()} />
  {:else}
    {#each environments.data ?? [] as env (env.id)}
      {const status = $derived((env.id === session.environment && current.data?.environment.id === env.id ? current.data : undefined) ?? statuses[env.id])}
      {const failure = $derived(failures[env.id])}
      {const active = $derived(env.id === session.environment)}
      <Section title={env.label} description={env.wsl ? `WSL ${env.wsl.version} distribution${env.wsl.isDefault ? ", default" : ""} · ${env.wsl.state}` : "This computer"}>
        {#snippet aside()}
          {#if active}<Chip tone="brand">In use</Chip>{:else}
            <Button variant="outline" size="sm" disabled={!env.available} onclick={() => void drafts.confirmLeave().then((go) => go && session.setEnvironment(env.id))}>Use this</Button>
          {/if}
          <Button variant="ghost" size="sm" disabled={checking[env.id] || !env.available} onclick={() => check(env, true)}>
            <RefreshCw class={checking[env.id] ? "animate-spin" : ""} />
            {status ? "Check again" : "Check"}
          </Button>
        {/snippet}

        {#if !env.available}
          <div class="p-4"><Notice tone="warning" title="Not available">{env.unavailableReason ?? "This environment cannot be used."}</Notice></div>
        {:else if failure}
          <div class="p-4"><ErrorState message={failure.message} detail={failure.detail} onretry={() => check(env, true)} /></div>
        {:else if !status}
          <Row
            title={checking[env.id] ? "Checking…" : "Not checked yet"}
            description={env.wsl && env.wsl.state !== "running"
              ? "This distribution is stopped. Checking it will start it, which takes a few seconds."
              : "Looking for Claude Code."}
          />
        {:else}
          {#if env.wsl && env.wsl.state !== "running"}
            <div class="p-4">
              <Notice tone="warning" title={`${env.wsl.name} is stopped`}>
                This is what was found last time. Check again starts it{active ? ", and so does opening another page while it is in use" : ""}.
              </Notice>
            </div>
          {/if}
          {#if status.installations.length === 0}
            {const hint = $derived(installHint(env))}
            <div class="flex flex-col gap-3 p-4">
              <Notice tone="warning" title="Claude Code is not installed here">
                Settings can still be viewed and edited. Options specific to your version appear once it is installed.
              </Notice>
              <div>
                <div class="text-fg font-medium">To install</div>
                <div class="bg-sunken rounded-control mt-1.5 flex items-center gap-2 py-1 pr-1 pl-3">
                  <code class="text-fg min-w-0 flex-1 truncate text-xs">{hint.command}</code>
                  <CopyButton text={hint.command} ariaLabel="Copy the install command" />
                </div>
                <p class="text-fg-muted mt-1.5 text-xs">{hint.note} Then press Check again.</p>
              </div>
            </div>
          {:else}
            {#each status.installations as installation (installation.path)}
              <Row title={installation.version ? `Claude Code ${installation.version}` : "Claude Code (version unknown)"} muted={!installation.active}>
                {#snippet meta()}
                  {#if installation.active}<Chip tone="success">Runs when you type claude</Chip>{/if}
                  <Chip>{methodLabel[installation.method]}</Chip>
                  {#if !installation.onPath}<Chip title="Found in a well-known folder, but not on your PATH">Not on PATH</Chip>{/if}
                  <code class="text-fg-muted text-xs break-all">{installation.path}</code>
                  {#if installation.problem}<span class="text-warning-fg text-xs">{installation.problem}</span>{/if}
                {/snippet}
                {#snippet control()}
                  <CopyButton text={installation.path} ariaLabel="Copy the executable path" />
                {/snippet}
              </Row>
            {/each}
            {#if status.installations.filter((installation) => installation.version).length > 1}
              <div class="p-4">
                <Notice tone="info" title="More than one installation">
                  Only the first one on your PATH runs. Keeping a single installation avoids confusion about which version and settings apply.
                </Notice>
              </div>
            {/if}
          {/if}
          {#if status.installations.some((installation) => installation.active)}
            <AccountAndUpdates environment={env} />
          {/if}
          <Row title="Configuration folder" description={status.environment.configDirOverridden ? "Set by the CLAUDE_CONFIG_DIR variable." : undefined}>
            {#snippet meta()}
              <code class="text-fg-muted text-xs break-all">{status.environment.configDir}</code>
            {/snippet}
            {#snippet control()}
              <CopyButton text={status.environment.configDir} ariaLabel="Copy the configuration folder path" />
            {/snippet}
          </Row>
        {/if}
      </Section>
    {/each}
  {/if}
</Page>
