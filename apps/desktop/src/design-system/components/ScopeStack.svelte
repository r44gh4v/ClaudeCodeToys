<!--
  The scope stack: four thin layers, one per configuration scope, with the
  highest-precedence scope on top. A filled layer means that scope sets the
  value; the widest layer is the one in effect. It answers "where does this
  value come from?" at a glance, on every setting.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";
  import type { ConfigScope } from "@/lib/ipc";
  import { scopeMeta, scopeOrder } from "../scope";

  interface Props {
    /** Scopes that set the value. */
    contributors: readonly ConfigScope[];
    /** The scope whose value is in effect. Absent when values are combined. */
    winner?: ConfigScope | null;
    /** Scopes that set a value Claude Code ignores there. */
    ignored?: readonly ConfigScope[];
    /** Values from every contributing scope are combined (lists). */
    combined?: boolean;
    class?: string;
  }

  let { contributors, winner = null, ignored = [], combined = false, class: className }: Props = $props();

  // Rendered top to bottom: managed first, user last.
  const layers = [...scopeOrder].reverse();

  const summary = $derived.by(() => {
    if (contributors.length === 0 && ignored.length === 0) return "Not set in any file. The built-in default applies.";
    const names = (scopes: readonly ConfigScope[]) => scopes.map((scope) => scopeMeta[scope].label).join(", ");
    const parts: string[] = [];
    if (contributors.length > 0) parts.push(`Set in: ${names(contributors)}.`);
    if (combined && contributors.length > 1) parts.push("The lists are combined.");
    else if (winner) parts.push(`In effect: ${scopeMeta[winner].label}.`);
    if (ignored.length > 0) parts.push(`Ignored in: ${names(ignored)}.`);
    return parts.join(" ");
  });
</script>

<span role="img" aria-label={summary} title={summary} data-scope-stack class={cn("inline-flex h-[18px] w-4 flex-col justify-between", className)}>
  {#each layers as scope (scope)}
    {const sets = $derived(contributors.includes(scope))}
    {const wins = $derived(sets && (combined || winner === scope))}
    <span
      data-set={sets ? "" : undefined}
      class={cn(
        "h-[3px] rounded-[1px] transition-[width] duration-150",
        sets ? scopeMeta[scope].dot : "bg-line-strong",
        wins ? "w-4" : sets ? "w-2.5 opacity-55" : "w-1.5",
        ignored.includes(scope) && "bg-warning w-2.5 opacity-100",
      )}
    ></span>
  {/each}
</span>
