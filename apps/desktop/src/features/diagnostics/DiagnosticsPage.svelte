<script lang="ts">
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import FailedRow from "@/components/FailedRow.svelte";
  import { Button, Card, Chip, CopyButton, LoadingRows, Page, Row, Section } from "@/design-system";
  import type { Finding, Severity } from "@/lib/ipc";
  import { relativeTime } from "@/lib/format";
  import { queryClient, useCommand } from "@/lib/query";
  import { connectionChecks } from "@/stores/connection-checks.svelte";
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

  // A check run on the MCP page since the app started: these checks take none of it in.
  const connections = $derived(connectionChecks.latest(session.environment, project?.path ?? null));

  // Notes are quiet: their dot takes no colour of its own.
  const groups: { severity: Severity; title: string; class?: string }[] = [
    { severity: "danger", title: "Fix these" },
    { severity: "warning", title: "Needs a look" },
    { severity: "info", title: "Good to know", class: "[&_[data-dot]]:bg-fg-subtle" },
  ];
  const findings = $derived(report.data?.findings ?? []);
  const serious = $derived(findings.filter((finding) => finding.severity !== "info").length);
  const notes = $derived(findings.length - serious);
  const ran = $derived(report.data ? `${report.data.checks.length} checks, ${relativeTime(report.data.ranAt)}` : "");

  /** A route such as `settings?scope=user&key=model` as a link. */
  function href(finding: Finding): string | null {
    return finding.route ? `#/${finding.route}` : null;
  }

  const asText = $derived(
    findings.map((finding) => `[${finding.severity}] ${finding.area}: ${finding.title}\n  ${finding.detail}`).join("\n\n") || "No problems found.",
  );
</script>

{#snippet checked()}
  <p class="text-fg-muted text-xs">Each of these was looked at:</p>
  <ul class="text-fg-muted mt-2 flex flex-col gap-1.5 text-xs">
    {#each report.data?.checks ?? [] as check (check)}
      <li class="min-w-0 wrap-anywhere">{check}</li>
    {/each}
  </ul>
{/snippet}

<Page title="Diagnostics" description="Looks for common problems. Nothing is changed.">
  {#snippet actions()}
    <!-- Never disabled: a check also starts on returning to the window, and that would take the keyboard off it. -->
    <Button variant="outline" onclick={() => report.refetch()}>
      <RefreshCw class={report.isFetching ? "animate-spin" : ""} /> Check again
    </Button>
    {#if report.data}<CopyButton text={asText} label="Copy report" variant="outline" size="default" />{/if}
  {/snippet}

  {#if report.isPending}
    <LoadingRows rows={1} label="Running checks" />
  {:else if report.error}
    <Section><FailedRow title={report.error.message} detail={report.error.detail} onretry={() => report.refetch()} /></Section>
  {:else if report.data}
    <!-- With problems to list, their groups are the verdict. -->
    {#if serious === 0}
      <!-- A step closer to the page's head than a section title stands. -->
      <Card class="-mt-2 flex flex-wrap items-center gap-x-8 gap-y-2">
        <div class="min-w-0 flex-1 basis-60">
          <h2 class="text-fg text-sm font-medium">{findings.length === 0 ? "Everything looks right" : "Nothing is wrong"}</h2>
          <p class="text-fg-muted mt-0.75 text-xs">
            {#if findings.length === 0}
              All {report.data.checks.length} checks passed.
            {:else}
              {report.data.checks.length} checks ran, with {notes} {notes === 1 ? "note" : "notes"}.
            {/if}
          </p>
        </div>
        <Chip tone="success">All good</Chip>
      </Card>
    {/if}

    {#each groups as group (group.severity)}
      {const members = $derived(findings.filter((finding) => finding.severity === group.severity))}
      {#if members.length > 0}
        <Section title={group.title} count={members.length} class={group.class}>
          {#each members as finding, index (`${finding.id}-${index}`)}
            {const link = $derived(href(finding))}
            <Row title={finding.title} description={finding.detail} mark={group.severity} backquoted>
              {#snippet control()}
                {#if link}
                  <Button variant="outline" href={link}>{finding.actionLabel ?? "Open"}</Button>
                {/if}
              {/snippet}
            </Row>
          {/each}
        </Section>
      {/if}
    {/each}

    <Section>
      {#if (mcp.data?.servers.length ?? 0) > 0}
        <!-- Wrapped, so that its button stands at the card's edge and not before the room of an arrow. -->
        <div class="*:rounded-[inherit]">
          <Row
            title={connections ? `MCP servers were checked ${relativeTime(connections.checkedAt)}` : "MCP servers have not been checked yet"}
            description={connections ? "The MCP servers page shows what was found." : undefined}
          >
            {#snippet control()}<Button variant="outline" href="#/mcp">Check connections</Button>{/snippet}
          </Row>
        </div>
      {/if}
      <Row title="What was checked" description={ran} details={checked} />
    </Section>
  {/if}
</Page>
