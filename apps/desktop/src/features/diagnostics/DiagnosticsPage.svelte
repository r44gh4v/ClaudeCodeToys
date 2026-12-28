<script lang="ts">
  import ArrowRight from "@lucide/svelte/icons/arrow-right";
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import Dot from "@lucide/svelte/icons/dot";
  import Info from "@lucide/svelte/icons/info";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { Button, CopyButton, ErrorState, LoadingRows, Page, Section } from "@/design-system";
  import { cn } from "@/lib/cn";
  import type { Finding, Severity } from "@/lib/ipc";
  import { relativeTime } from "@/lib/format";
  import { queryClient, useCommand } from "@/lib/query";
  import { useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";

  const projects = useProjects();
  const project = $derived(projects.data?.find((item) => item.id === session.projectId));
  // Checked each time the page opens: the Overview runs the same checks, and
  // what it found a moment ago may be fixed by now. A check it started that is
  // still running is dropped, or its answer would be taken as this page's.
  void queryClient.cancelQueries({ queryKey: ["diagnostics_run"] });
  const report = useCommand(
    "diagnostics_run",
    () => ({ environment: session.environment, projectRoot: project?.path ?? null }),
    { enabled: () => !projects.isPending, staleTime: 0 },
  );

  // Reads the configuration only: nothing is connected to.
  const mcp = useCommand("mcp_list", () => ({ environment: session.environment, projectRoot: project?.path ?? null }), {
    enabled: () => !projects.isPending,
  });

  const groups: { severity: Severity; title: string; icon: typeof Info; tone: string }[] = [
    { severity: "danger", title: "Fix these", icon: CircleAlert, tone: "text-danger" },
    { severity: "warning", title: "Worth a look", icon: TriangleAlert, tone: "text-warning-fg" },
    { severity: "info", title: "Good to know", icon: Info, tone: "text-info" },
  ];
  const findings = $derived(report.data?.findings ?? []);
  const serious = $derived(findings.filter((finding) => finding.severity !== "info").length);

  /** A route such as `settings?scope=user&key=model` as a link. */
  function href(finding: Finding): string | null {
    return finding.route ? `#/${finding.route}` : null;
  }

  const asText = $derived(
    findings.map((finding) => `[${finding.severity}] ${finding.area}: ${finding.title}\n  ${finding.detail}`).join("\n\n") || "No problems found.",
  );
</script>

<Page
  title="Diagnostics"
  description="Checks your Claude Code setup for common problems. It reads your configuration and what is already known about this environment. No session is started, nothing is connected to and nothing is changed."
>
  {#snippet actions()}
    {#if report.data}<CopyButton text={asText} label="Copy report" variant="outline" size="default" />{/if}
    <!-- Never disabled: a check also starts on returning to the window, and that would take the keyboard off it. -->
    <Button variant="outline" onclick={() => report.refetch()}>
      <RefreshCw class={report.isFetching ? "animate-spin" : ""} /> Check again
    </Button>
  {/snippet}

  {#if report.isPending}
    <LoadingRows rows={4} label="Running checks" />
  {:else if report.error}
    <ErrorState message={report.error.message} detail={report.error.detail} onretry={() => report.refetch()} />
  {:else if report.data}
    <!-- The verdict first. -->
    <section class="bg-surface rounded-surface shadow-raised flex items-center gap-4 border-[length:var(--border-w)] px-5 py-4">
      {#if findings.length === 0}
        <CircleCheck class="text-success size-8 shrink-0" />
        <div>
          <h2 class="text-fg text-lg">Everything looks right</h2>
          <p class="text-fg-muted">All {report.data.checks.length} checks passed, {relativeTime(report.data.ranAt)}.</p>
        </div>
      {:else}
        {#if serious > 0}<TriangleAlert class="text-warning-fg size-8 shrink-0" />{:else}<Info class="text-info size-8 shrink-0" />{/if}
        <div>
          <h2 class="text-fg text-lg">
            {serious > 0 ? `${serious} ${serious === 1 ? "thing needs" : "things need"} attention` : "Nothing is wrong"}
          </h2>
          <p class="text-fg-muted">
            {report.data.checks.length} checks ran {relativeTime(report.data.ranAt)}{findings.length > serious ? `, with ${findings.length - serious} ${findings.length - serious === 1 ? "note" : "notes"}` : ""}.
          </p>
        </div>
      {/if}
    </section>

    {#each groups as group (group.severity)}
      {const members = $derived(findings.filter((finding) => finding.severity === group.severity))}
      {#if members.length > 0}
        <Section title={group.title}>
          {#snippet aside()}<span class="text-fg-subtle text-xs tabular-nums">{members.length}</span>{/snippet}
          {#each members as finding, index (`${finding.id}-${index}`)}
            {const link = $derived(href(finding))}
            <div class="flex items-start gap-3 px-4 py-3">
              <group.icon class={cn("mt-0.5 size-4 shrink-0", group.tone)} aria-hidden="true" />
              <div class="min-w-0 flex-1">
                <div class="text-fg font-medium">{finding.title}</div>
                <p class="text-fg-muted mt-0.5 max-w-[70ch] break-words">{finding.detail}</p>
                <div class="text-fg-subtle mt-1 text-xs">{finding.area}</div>
              </div>
              {#if link}
                <Button variant="outline" size="sm" href={link}>{finding.actionLabel ?? "Open"} <ArrowRight /></Button>
              {/if}
            </div>
          {/each}
        </Section>
      {/if}
    {/each}

    {#if (mcp.data?.servers.length ?? 0) > 0}
      <p class="text-fg-muted">
        Diagnostics does not connect to MCP servers. To see whether yours respond, use
        <a class="text-brand-fg font-medium underline underline-offset-2" href="#/mcp">Check connections on the MCP servers page</a>.
      </p>
    {/if}

    <Section title="What was checked" plain>
      <ul class="grid grid-cols-1 gap-x-8 gap-y-1.5 sm:grid-cols-2">
        {#each report.data.checks as check (check)}
          <li class="text-fg-muted flex items-start gap-1"><Dot class="text-fg-subtle mt-0.5 size-4 shrink-0" aria-hidden="true" /> {check}</li>
        {/each}
      </ul>
    </Section>
  {/if}
</Page>
