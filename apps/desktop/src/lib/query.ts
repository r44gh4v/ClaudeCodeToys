/**
 * Backend data as cached, reactive queries.
 *
 * `useCommand` runs a contract command and keeps its result fresh. Data is
 * refetched when the window regains focus, which is how changes made by
 * Claude Code or a text editor show up without any polling.
 */
import { QueryClient, createQuery, keepPreviousData } from "@tanstack/svelte-query";
import { BackendError, type CommandArgs, type CommandName, type CommandResult, backend } from "@/lib/ipc";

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
