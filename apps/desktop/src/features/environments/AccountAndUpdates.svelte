<!--
  Sign-in status and updates. Both run Claude Code, and only when a button is
  pressed. Nothing about the account is kept: the Overview is told whether the
  last check found you signed in, until the app is closed.
-->
<script lang="ts">
  import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    Button,
    Row,
  } from "@/design-system";
  import { type AuthStatus, type EnvironmentInfo, backend, toBackendError } from "@/lib/ipc";
  import { runner } from "@/stores/runner.svelte";
  import { signIns } from "@/stores/sign-in.svelte";

  let { environment }: { environment: EnvironmentInfo } = $props();

  let status = $state<AuthStatus | null>(null);
  let failure = $state<string | null>(null);
  let checking = $state(false);
  let confirming = $state(false);

  async function check() {
    if (checking) return;
    checking = true;
    failure = null;
    try {
      status = await backend.call("claude_auth_status", { environment: environment.id, refresh: false });
      signIns.note(environment.id, status.signedIn ?? null);
    } catch (error) {
      signIns.forget(environment.id);
      status = null;
      failure = toBackendError(error).message;
    } finally {
      checking = false;
    }
  }

  function update() {
    confirming = false;
    void runner.start(`Updating Claude Code in ${environment.label}`, "claude update", { cmd: "claude_update", args: { environment: environment.id } });
  }

  const summary = $derived.by(() => {
    if (failure) return failure;
    if (!status) return "Asks Claude Code whether you are signed in. Your sign-in file is not read.";
    if (status.signedIn === true) return status.method ? `Signed in (${status.method}).` : "Signed in.";
    if (status.signedIn === false) return "Not signed in. Run claude in a terminal to sign in.";
    return "Claude Code's answer could not be read. Run claude auth status in a terminal to see it.";
  });
</script>

<Row title="Sign-in">
  {#snippet meta()}
    <span class="text-fg-muted text-xs" role="status">{summary}</span>
  {/snippet}
  {#snippet control()}
    <!-- Not disabled while it reads: that would take the keyboard off it. -->
    <Button variant="outline" size="sm" aria-disabled={checking} onclick={check}>{checking ? "Checking…" : "Check sign-in"}</Button>
  {/snippet}
</Row>
<Row title="Updates" description="Runs claude update, which uses the network.">
  {#snippet control()}
    <Button variant="outline" size="sm" disabled={runner.busy} onclick={() => (confirming = true)}>Update Claude Code…</Button>
  {/snippet}
</Row>

<AlertDialog open={confirming} onOpenChange={(open) => (confirming = open)}>
  <AlertDialogContent>
    <AlertDialogHeader>
      <AlertDialogTitle>Update Claude Code in {environment.label}?</AlertDialogTitle>
      <AlertDialogDescription>
        This runs claude update. It connects to the network and may install a newer version. If Claude Code was installed with a package manager, it is updated
        through that. It cannot be stopped once started, so that the installation is not left half-updated.
      </AlertDialogDescription>
    </AlertDialogHeader>
    <AlertDialogFooter>
      <AlertDialogCancel>Cancel</AlertDialogCancel>
      <AlertDialogAction onclick={update}>Update</AlertDialogAction>
    </AlertDialogFooter>
  </AlertDialogContent>
</AlertDialog>
