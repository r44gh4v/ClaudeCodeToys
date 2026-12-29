/**
 * The answer styles found for the chosen computer and project: yours, the
 * project's and those of plugins. They are offered beside the built-in ones
 * wherever an answer style is chosen.
 */
import { useCommand } from "@/lib/query";
import { useProjects } from "@/stores/context.svelte";
import { session } from "@/stores/session.svelte";

export function useAnswerStyles(): { readonly found: readonly { name: string; description: string }[] } {
  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  const documents = useCommand(
    "docs_list",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null, kinds: ["output-style"] }),
    { enabled: () => !projects.isPending },
  );
  const found = $derived((documents.data?.items ?? []).map((style) => ({ name: style.name, description: style.description })));
  return {
    get found() {
      return found;
    },
  };
}
