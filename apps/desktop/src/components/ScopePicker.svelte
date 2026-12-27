<!--
  Chooses which configuration scope a page shows. The choice lives in the
  address (`?scope=`), so links and the back button work.
-->
<script lang="ts" module>
  import type { ConfigScope } from "@/lib/ipc";

  export type ScopeChoice = ConfigScope | "effective";

  /** Reads the scope from the address, falling back to one that is usable. */
  export function scopeFromQuery(value: string | undefined, hasProject: boolean, allowed: readonly ScopeChoice[], fallback: ScopeChoice = "user"): ScopeChoice {
    const wanted = allowed.find((scope) => scope === value);
    if (!wanted) return fallback;
    if ((wanted === "project" || wanted === "local") && !hasProject) return fallback;
    return wanted;
  }
</script>

<script lang="ts">
  import { Segmented, scopeMeta } from "@/design-system";
  import { router } from "@/navigation/router.svelte";

  interface Props {
    value: ScopeChoice;
    hasProject: boolean;
    /** Scopes offered, in order. */
    scopes?: readonly ScopeChoice[];
    /** The scope that needs no `?scope=` in the address. */
    fallback?: ScopeChoice;
  }

  let { value, hasProject, scopes = ["user", "project", "local", "managed", "effective"], fallback = "user" }: Props = $props();

  const options = $derived(
    scopes.map((scope) => {
      if (scope === "effective") {
        return { value: scope, label: "In effect", title: "The combined result Claude Code uses, and where each part comes from" };
      }
      const needsProject = (scope === "project" || scope === "local") && !hasProject;
      return {
        value: scope,
        label: scopeMeta[scope].label,
        title: needsProject ? "Choose a project first" : scopeMeta[scope].affects,
        disabled: needsProject,
      };
    }),
  );
</script>

<Segmented label="Which level" {value} {options} onchange={(next) => router.replaceQuery({ scope: next === fallback ? undefined : next })} />
