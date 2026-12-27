/**
 * Backend data as cached, reactive queries.
 *
 * `useCommand` runs a contract command and keeps its result fresh. Data is
 * refetched when the window regains focus, which is how changes made by
 * Claude Code or a text editor show up without any polling.
 */
import { QueryClient, createQuery, focusManager, keepPreviousData } from "@tanstack/svelte-query";
import { BackendError, type CommandArgs, type CommandName, type CommandResult, backend } from "@/lib/ipc";

// The library only listens for the page being hidden. Switching from an
// editor or a terminal back to a visible window does not hide anything.
focusManager.setEventListener((setFocused) => {
  if (typeof window === "undefined") return;
  const focus = () => setFocused(true);
  const blur = () => setFocused(false);
  const visibility = () => setFocused(document.visibilityState !== "hidden");
  window.addEventListener("focus", focus);
  window.addEventListener("blur", blur);
  document.addEventListener("visibilitychange", visibility);
  return () => {
    window.removeEventListener("focus", focus);
    window.removeEventListener("blur", blur);
    document.removeEventListener("visibilitychange", visibility);
  };
});

/** Results read from files that other programs write: read again on every return to the window. */
const READ_FROM_FILES: readonly CommandName[] = ["config_read", "settings_overview", "docs_list", "docs_search", "docs_skill_files", "hooks_list", "mcp_list", "plugins_list", "history_list", "history_detail", "profiles_compare", "conversations_list", "diagnostics_run"];

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 15_000,
      gcTime: 5 * 60_000,
      refetchOnWindowFocus: true,
      retry: (failures, error) => error instanceof BackendError && error.retryable && failures < 1,
    },
  },
});

interface CommandOptions {
  /** Reactive switch: the query waits while this returns false. */
  enabled?: () => boolean;
  /** Milliseconds a result stays fresh. */
  staleTime?: number;
  /** While new arguments are being fetched, keep showing the last result instead of nothing. */
  keepPrevious?: boolean;
}

export function useCommand<K extends CommandName>(cmd: K, args: () => CommandArgs<K>, options: CommandOptions = {}) {
  return createQuery<CommandResult<K>, BackendError>(() => {
    const current = args();
    return {
      queryKey: [cmd, current],
      queryFn: () => backend.request(cmd, current),
      enabled: options.enabled?.() ?? true,
      staleTime: options.staleTime,
      refetchOnWindowFocus: READ_FROM_FILES.includes(cmd) ? "always" : true,
      placeholderData: options.keepPrevious ? keepPreviousData : undefined,
    };
  });
}

/** Call after any change so every view reflects it. */
export function refreshAll(): Promise<void> {
  return queryClient.invalidateQueries();
}

/** Marks the results of specific commands as out of date. */
export function refresh(...commands: CommandName[]): Promise<void> {
  return queryClient.invalidateQueries({
    predicate: (query) => commands.includes(query.queryKey[0] as CommandName),
  });
}
