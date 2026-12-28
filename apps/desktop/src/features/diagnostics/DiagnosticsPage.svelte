<script lang="ts">
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { Button, Card, Chip, CopyButton, ErrorState, LoadingRows, Page, Row, Section } from "@/design-system";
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

  const groups: { severity: Severity; title: string }[] = [
    { severity: "danger", title: "Fix these" },
    { severity: "warning", title: "Worth a look" },
    { severity: "info", title: "Good to know" },
  ];
  const findings = $derived(report.data?.findings ?? []);
  const serious = $derived(findings.filter((finding) => finding.severity !== "info").length);
  const notes = $derived(findings.length - serious);

  /** A route such as `settings?scope=user&key=model` as a link. */
  function href(finding: Finding): string | null {
    return finding.route ? `#/${finding.route}` : null;
  }

  const asText = $derived(
    findings.map((finding) => `[${finding.severity}] ${finding.area}: ${finding.title}\n  ${finding.detail}`).join("\n\n") || "No problems found.",
  );
</script>

<Page title="Diagnostics" description="Checks your setup for common problems, without starting a session, connecting to anything or changing anything.">
  {#snippet actions()}
    {#if report.data}<CopyButton text={asText} label="Copy report" variant="outline" size="default" />{/if}
    <!-- Never disabled: a check also starts on returning to the window, and that would take the keyboard off it. -->
    <Button onclick={() => report.refetch()}>
      <RefreshCw class={report.isFetching ? "animate-spin" : ""} /> Check again
    </Button>
  {/snippet}

  {#if report.isPending}
    <LoadingRows rows={4} label="Running checks" />
  {:else if report.error}
    <ErrorState message={report.error.message} detail={report.error.detail} onretry={() => report.refetch()} />
  {:else if report.data}
    <!-- The verdict first. -->
    <Card class="flex flex-wrap items-center gap-x-8 gap-y-2">
      <div class="min-w-0 flex-1 basis-60">
        <h2 class="text-fg text-sm font-medium">
          {#if findings.length === 0}
            Everything looks right
          {:else}
            {serious > 0 ? `${serious} ${serious === 1 ? "thing needs" : "things need"} attention` : "Nothing is wrong"}
          {/if}
        </h2>
        <p class="text-fg-muted mt-0.75 text-xs">
          {#if findings.length === 0}
            All {report.data.checks.length} checks passed, {relativeTime(report.data.ranAt)}.
          {:else}
            {report.data.checks.length} checks ran {relativeTime(report.data.ranAt)}{notes > 0 ? `, with ${notes} ${notes === 1 ? "note" : "notes"}` : ""}.
          {/if}
        </p>
      </div>
      {#if serious === 0}
        <Chip tone="success">All good</Chip>
      {:else}
        <Chip tone={findings.some((finding) => finding.severity === "danger") ? "danger" : "warning"}>Needs a look</Chip>
      {/if}
    </Card>

    {#each groups as group (group.severity)}
      {const members = $derived(findings.filter((finding) => finding.severity === group.severity))}
      {#if members.length > 0}
        <Section title={group.title} count={members.length}>
          {#each members as finding, index (`${finding.id}-${index}`)}
            {const link = $derived(href(finding))}
            <Row title={finding.title} description={finding.detail} mark={group.severity} backquoted>
              {#snippet meta()}
                <span class="text-fg-subtle text-caption">{finding.area}</span>
              {/snippet}
              {#snippet control()}
                {#if link}
                  <Button variant="outline" size="sm" href={link}>{finding.actionLabel ?? "Open"}</Button>
                {/if}
              {/snippet}
            </Row>
          {/each}
        </Section>
      {/if}
    {/each}

    {#if (mcp.data?.servers.length ?? 0) > 0}
      <p class="text-fg-muted px-row-x text-xs">
        Diagnostics does not connect to MCP servers. To see whether yours respond, use
        <a class="text-brand-fg font-medium underline underline-offset-2" href="#/mcp">Check connections on the MCP servers page</a>.
      </p>
    {/if}

    <Section title="What was checked" count={report.data.checks.length} plain>
      <Card>
        <ul class="text-fg-muted grid grid-cols-1 gap-x-8 gap-y-2 text-xs sm:grid-cols-2">
          {#each report.data.checks as check (check)}
            <li class="min-w-0 wrap-anywhere">{check}</li>
          {/each}
        </ul>
      </Card>
    </Section>
  {/if}
</Page>
