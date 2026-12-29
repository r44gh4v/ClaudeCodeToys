<!--
  The entries of a menu that chooses the environment: each with what it is,
  why one cannot be chosen, and the way to the Environments page. Goes inside
  a DropdownMenuContent. The title bar and the level sentence share it.
-->
<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Monitor from "@lucide/svelte/icons/monitor";
  import Terminal from "@lucide/svelte/icons/terminal";
  import { DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator } from "@/design-system";
  import type { EnvironmentInfo } from "@/lib/ipc";
  import { router } from "@/navigation/router.svelte";
  import { useEnvironmentStatus, useEnvironments } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { switchEnvironment } from "./environment";

  const environments = useEnvironments();
  const status = useEnvironmentStatus();

  function describe(env: EnvironmentInfo): string {
    if (!env.available) return env.unavailableReason ?? "Not available";
    const where = env.wsl ? `WSL ${env.wsl.version} · ${env.wsl.state}` : "This computer";
    // The version is told here and on Overview, not in the title bar.
    const version = env.id === session.environment ? status.data?.activeVersion : null;
    return version ? `${where} · Claude Code ${version}` : where;
  }
</script>

<DropdownMenuGroup>
  <DropdownMenuLabel>Environment</DropdownMenuLabel>
  {#each environments.data ?? [] as env (env.id)}
    <DropdownMenuItem disabled={!env.available} onSelect={() => void switchEnvironment(env.id)}>
      {#if env.wsl}<Terminal />{:else}<Monitor />{/if}
      <div class="min-w-0 flex-1">
        <div class="truncate">{env.label}</div>
        <div class="text-fg-subtle truncate text-caption">{describe(env)}</div>
      </div>
      {#if env.id === session.environment}<Check class="text-brand-fg" />{/if}
    </DropdownMenuItem>
  {/each}
</DropdownMenuGroup>
<DropdownMenuSeparator />
<DropdownMenuItem onSelect={() => router.navigate("environments")}>Manage environments…</DropdownMenuItem>
