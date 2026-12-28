<script lang="ts">
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { toast } from "svelte-sonner";
  import InstallSteps from "@/components/InstallSteps.svelte";
  import { Button, Chip, CopyButton, ErrorState, LoadingRows, Page, Row, Section } from "@/design-system";
  import AccountAndUpdates from "./AccountAndUpdates.svelte";
  import { severalNote, typedCopy } from "./installations";
  import { BackendError, type EnvironmentInfo, type EnvironmentStatus, type InstallMethod, backend, toBackendError } from "@/lib/ipc";
  import { dateTime, relativeTime } from "@/lib/format";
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
    if (looking) return;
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
    if (checking[env.id]) return;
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
</script>

<Page title="Environments" description="Each place Claude Code can be installed, such as Windows or a WSL distribution, has its own version and configuration.">
  {#snippet actions()}
    <Button variant="outline" aria-disabled={looking} onclick={lookEverywhere}>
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
          <Button variant="ghost" size="sm" disabled={!env.available} aria-disabled={checking[env.id] ?? false} onclick={() => check(env, true)}>
            <RefreshCw class={checking[env.id] ? "animate-spin" : ""} />
            {status ? "Check again" : "Check"}
          </Button>
        {/snippet}

        {#if !env.available}
          <div role="alert">
            <Row title="Not available" description={env.unavailableReason ?? "This environment cannot be used."} mark="warning" />
          </div>
        {:else if failure}
          <div class="px-row-x py-row-y"><ErrorState message={failure.message} detail={failure.detail} onretry={() => check(env, true)} /></div>
        {:else if !status}
          <Row
            title={checking[env.id] ? "Checking…" : "Not checked yet"}
            description={env.wsl && env.wsl.state !== "running"
              ? "This distribution is stopped. Checking it will start it, which takes a few seconds."
              : "Looking for Claude Code."}
          />
        {:else}
          {#if env.wsl && env.wsl.state !== "running"}
            <div role="alert">
              <Row
                title={`${env.wsl.name} is stopped`}
                description={`This is what was found last time. Check again starts it${active ? ", and so does opening another page while it is in use" : ""}.`}
                mark="warning"
              />
            </div>
          {/if}
          {#if status.installations.length === 0}
            <div role="alert">
              <Row
                title="Claude Code is not installed here"
                description="Settings can still be viewed and edited. Options specific to your version appear once it is installed."
                mark="warning"
              />
            </div>
            <div class="px-row-x py-row-y flex flex-col gap-3">
              {#if status.searched.length > 0}
                <div class="text-fg-muted text-xs">
                  Looked for in the folders on your PATH, and in:
                  <ul class="mt-1 flex flex-col gap-0.5" aria-label="Other folders searched">
                    {#each status.searched as folder (folder)}<li><code class="wrap-anywhere">{folder}</code></li>{/each}
                  </ul>
                </div>
              {/if}
              <InstallSteps {env} checking={checking[env.id] ?? false} oncheck={() => check(env, true)} />
            </div>
          {:else}
            {const typed = $derived(typedCopy(status.installations))}
            {const several = $derived(severalNote(status.installations))}
            {#each status.installations as installation (installation.path)}
              <Row title={installation.version ? `Claude Code ${installation.version}` : "Claude Code (version unknown)"} code={installation.path} muted={!installation.active}>
                {#snippet meta()}
                  {#if installation === typed}<Chip tone="success">Runs when you type claude</Chip>{/if}
                  {#if installation.active && installation !== typed}<Chip tone="info" title="The version and options shown in this app come from this one">Used by this app</Chip>{/if}
                  <Chip title={installation.method === "unknown" ? undefined : "A guess from the folder it is in"}>
                    {methodLabel[installation.method]}{installation.method === "unknown" ? "" : " (guess)"}
                  </Chip>
                  {#if !installation.onPath}<Chip title="Found in a well-known folder, but not on your PATH">Not on PATH</Chip>{/if}
                  {#if installation.resolvedPath && installation.resolvedPath !== installation.path}
                    <span class="text-fg-muted w-full text-xs wrap-anywhere">Points to <code>{installation.resolvedPath}</code></span>
                  {/if}
                  {#if installation.problem}<span class="text-warning-fg w-full text-xs">{installation.problem}</span>{/if}
                {/snippet}
                {#snippet control()}
                  <CopyButton text={installation.path} ariaLabel="Copy the executable path" />
                {/snippet}
              </Row>
            {/each}
            {#if several}
              <div role="status">
                <Row title="More than one installation" description={several} />
              </div>
            {/if}
          {/if}
          {#if status.installations.some((installation) => installation.active)}
            <AccountAndUpdates environment={env} />
          {/if}
          <Row
            title="Configuration folder"
            description={status.environment.configDirOverridden ? "Set by the CLAUDE_CONFIG_DIR variable." : undefined}
            code={status.environment.configDir}
          >
            {#snippet control()}
              <CopyButton text={status.environment.configDir} ariaLabel="Copy the configuration folder path" />
            {/snippet}
          </Row>
          <p class="text-fg-subtle px-row-x py-3 text-xs">
            Checked <time datetime={status.checkedAt} title={dateTime(status.checkedAt)}>{relativeTime(status.checkedAt)}</time>.
            {#if status.recordedInstallMethod}Claude Code records its install method as "{status.recordedInstallMethod}".{/if}
          </p>
        {/if}
      </Section>
    {/each}
  {/if}
</Page>
