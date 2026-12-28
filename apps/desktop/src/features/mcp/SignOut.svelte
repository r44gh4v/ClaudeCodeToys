<!-- "Sign out" for one server, run for the user once they accept what is lost. -->
<script lang="ts">
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/design-system";
  import type { McpServer } from "@/lib/ipc";
  import { runner } from "@/stores/runner.svelte";

  interface Props {
    server: McpServer;
    /** The chosen project's folder, where its servers are known. */
    cwd: string | null | undefined;
  }

  let { server, cwd }: Props = $props();
  let asking = $state(false);

  function signOut() {
    asking = false;
    void runner.run(`Signing out of ${server.name}`, ["mcp", "logout", server.name], { cwd });
  }
</script>

<Button variant="ghost" size="sm" disabled={runner.busy} aria-label={`Sign out of ${server.name}`} onclick={() => (asking = true)}>Sign out</Button>

<Dialog bind:open={asking}>
  <DialogContent class="sm:max-w-md">
    <DialogHeader>
      <DialogTitle>Sign out of "{server.name}"?</DialogTitle>
      <DialogDescription>
        Claude Code deletes the sign-in it has stored for this server. If the server needs one, Claude cannot use its tools until you sign in again.
        Keys and headers written in your settings stay. If the service lists connected apps, you can remove Claude Code there too.
      </DialogDescription>
    </DialogHeader>
    <DialogFooter>
      <Button variant="outline" onclick={() => (asking = false)}>Stay signed in</Button>
      <Button variant="destructive" onclick={signOut}>Sign out</Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
