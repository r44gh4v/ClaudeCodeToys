<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import { Button, Card, CodeText, ErrorState, Page, Section, Segmented } from "@/design-system";
  import { compact, count } from "@/lib/format";
  import type { TokenTotals } from "@/lib/ipc";
  import { useCommand } from "@/lib/query";
  import { projectName } from "@/lib/project-name";
  import { router } from "@/navigation/router.svelte";
  import { useProjects } from "@/stores/context.svelte";
  import { session } from "@/stores/session.svelte";
  import { toast } from "svelte-sonner";
  import { BackendError } from "@/lib/ipc";
  import { saveTextFile } from "@/lib/native";
  import DayBars from "./DayBars.svelte";
  import { COST_COVERS, usageCsv } from "./export";

  const ranges = [
    { value: "7", label: "7 days" },
    { value: "30", label: "30 days" },
    { value: "90", label: "90 days" },
  ] as const;
  const range = $derived(ranges.find((option) => option.value === router.location.query.days)?.value ?? "30");

  const projects = useProjects();
  const usage = useCommand("usage_summary", () => ({ environment: session.environment, days: Number(range) }), { staleTime: 60_000 });

  const sum = (tokens: TokenTotals) => tokens.input + tokens.output + tokens.cacheRead + tokens.cacheWrite;
  const money = new Intl.NumberFormat(undefined, { style: "currency", currency: "USD", maximumFractionDigits: 2 });

  let asTable = $state(false);

  // Dates read as they do on the chart's axis, with the year once where both ends share it.
  const short = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", timeZone: "UTC" });
  const dated = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
  function period(from: string, to: string): string {
    const format = from.slice(0, 4) === to.slice(0, 4) ? short : dated;
    return `${format.format(new Date(`${from}T00:00:00Z`))} to ${dated.format(new Date(`${to}T00:00:00Z`))}`;
  }

  async function exportFigures() {
    if (!usage.data) return;
    try {
      const outcome = await saveTextFile(`claude-code-usage-${usage.data.from}-to-${usage.data.to}.csv`, usageCsv(usage.data));
      if (outcome.kind === "cancelled") return;
      toast.success(outcome.kind === "saved" ? `Saved the figures to ${outcome.path}` : "Downloaded the figures", {
        description: "The file holds folder names, model names and counts.",
      });
    } catch (error) {
      toast.error(error instanceof BackendError ? error.message : "The figures could not be saved.");
    }
  }

  const parts = $derived(
    usage.data
      ? [
          { label: "Input", hint: "Text sent to the model that was not already cached", value: usage.data.totals.input },
          { label: "Output", hint: "Text the model wrote, including its thinking", value: usage.data.totals.output },
          { label: "Read from cache", hint: "Earlier context reused at a lower rate", value: usage.data.totals.cacheRead },
          { label: "Written to cache", hint: "Context stored so later requests can reuse it", value: usage.data.totals.cacheWrite },
        ]
      : [],
  );
  const modelPeak = $derived(Math.max(1, ...(usage.data?.models ?? []).map((model) => sum(model.tokens))));
  const activeDays = $derived((usage.data?.days ?? []).filter((day) => day.messages > 0).length);
</script>

<Page title="Usage" description="How much Claude Code has been used on this computer, read from its own session records; nothing is sent anywhere.">
  {#snippet actions()}
    {#if usage.data && usage.data.messages > 0}
      <Button variant="outline" onclick={exportFigures}><Download /> Export figures</Button>
    {/if}
  {/snippet}
  {#snippet toolbar()}
    <Segmented label="Period" value={range} options={ranges} onchange={(next) => router.replaceQuery({ days: next === "30" ? undefined : next })} />
    {#if usage.data}
      <span class="text-fg-muted text-xs">{period(usage.data.from, usage.data.to)} (UTC)</span>
    {/if}
  {/snippet}

  {#if usage.isPending}
    <!-- The shape of the figures and the chart that follow. -->
    <div role="status" aria-label="Reading session records" aria-busy="true" class="gap-section flex flex-col">
      <div class="bg-surface rounded-surface shadow-control px-row-x py-row-y border-[length:var(--border-w)]" aria-hidden="true">
        <div class="bg-hover h-2.5 w-20 animate-pulse rounded-xs"></div>
        <div class="bg-hover mt-2 h-8 w-32 animate-pulse rounded-xs"></div>
        <div class="border-line-subtle mt-5 grid grid-cols-2 gap-x-6 gap-y-3 border-t pt-4 sm:grid-cols-4">
          {#each { length: 4 }, index (index)}<div class="bg-hover h-8 animate-pulse rounded-xs opacity-60"></div>{/each}
        </div>
      </div>
      <div class="bg-surface rounded-surface shadow-control px-row-x py-row-y border-[length:var(--border-w)]" aria-hidden="true">
        <div class="bg-hover h-48 animate-pulse rounded-xs opacity-60"></div>
      </div>
    </div>
  {:else if usage.error}
    <ErrorState message={usage.error.message} detail={usage.error.detail} onretry={() => usage.refetch()} />
  {:else if usage.data && usage.data.messages === 0}
    <Card class="flex flex-col items-center gap-3 py-12 text-center">
      <h2 class="text-fg font-medium">No usage in this period</h2>
      <p class="text-fg-muted max-w-[52ch] text-xs">Nothing was recorded here in these days. Claude Code keeps its session records for a limited time, so older usage may no longer be available.</p>
      {#if range !== "90"}<Button variant="outline" onclick={() => router.replaceQuery({ days: "90" })}>Show the last 90 days</Button>{/if}
    </Card>
  {:else if usage.data}
    <!-- The headline: one figure leads, its parts and context follow. -->
    <Card>
      <!-- Lined up at the top, so that the labels share one line and the big figure reaches further down. -->
      <div class="flex flex-wrap items-start gap-x-10 gap-y-4">
        <div>
          <div class="text-fg-muted text-xs">Tokens used</div>
          <div class="text-fg mt-1 text-3xl font-semibold tracking-tight tabular-nums" title={count(sum(usage.data.totals))}>{compact(sum(usage.data.totals))}</div>
        </div>
        <dl class="flex flex-wrap gap-x-8 gap-y-3">
          <div><dt class="text-fg-muted text-xs">Responses</dt><dd class="text-fg text-lg tabular-nums">{count(usage.data.messages)}</dd></div>
          <div><dt class="text-fg-muted text-xs">Sessions</dt><dd class="text-fg text-lg tabular-nums">{count(usage.data.sessions)}</dd></div>
          <div><dt class="text-fg-muted text-xs">Days active</dt><dd class="text-fg text-lg tabular-nums">{activeDays} of {usage.data.days.length}</dd></div>
          {#if usage.data.largestContext !== null && usage.data.largestContext !== undefined}
            <div>
              <dt class="text-fg-muted text-xs">Largest conversation size <span class="text-fg-subtle" title="The most input one response was sent, worked out from the token counts."><span aria-hidden="true">·</span> <span>Derived</span></span></dt>
              <dd class="text-fg text-lg tabular-nums" title={`${count(usage.data.largestContext)} tokens`}>{compact(usage.data.largestContext)}</dd>
            </div>
          {/if}
          {#if usage.data.recordedCostUsd !== null && usage.data.recordedCostUsd !== undefined}
            <div>
              <dt class="text-fg-muted text-xs">Cost <span class="text-fg-subtle" title={`Claude Code's own estimate at list price. Not a bill. ${COST_COVERS}`}><span aria-hidden="true">·</span> <span>Estimate</span></span></dt>
              <dd class="text-fg text-lg tabular-nums">{money.format(usage.data.recordedCostUsd)}</dd>
            </div>
          {/if}
        </dl>
      </div>
      <dl class="border-line-subtle mt-5 grid grid-cols-2 gap-x-6 gap-y-3 border-t pt-4 sm:grid-cols-4">
        {#each parts as part (part.label)}
          <div title={part.hint}>
            <dt class="text-fg-muted text-xs">{part.label}</dt>
            <dd class="text-fg font-medium tabular-nums" title={count(part.value)}>{compact(part.value)}</dd>
          </div>
        {/each}
      </dl>
    </Card>

    <Section title="Tokens per day" plain>
      {#snippet aside()}
        <Button variant="outline" size="sm" aria-pressed={asTable} onclick={() => (asTable = !asTable)}>{asTable ? "Show as chart" : "Show as table"}</Button>
      {/snippet}
      <div class="bg-surface rounded-surface shadow-control px-row-x py-row-y border-[length:var(--border-w)]">
        {#if asTable}
          <div class="max-h-80 overflow-auto">
            <table class="w-full text-left tabular-nums">
              <thead class="text-fg-muted text-xs">
                <tr>
                  <th class="py-1.5 pr-4 font-medium">Day</th>
                  <th class="py-1.5 pr-4 text-right font-medium">Tokens</th>
                  <th class="py-1.5 pr-4 text-right font-medium">Input</th>
                  <th class="py-1.5 pr-4 text-right font-medium">Output</th>
                  <th class="py-1.5 pr-4 text-right font-medium">Responses</th>
                  <th class="py-1.5 text-right font-medium">Sessions</th>
                </tr>
              </thead>
              <tbody class="divide-line-subtle divide-y">
                {#each [...usage.data.days].reverse() as day (day.date)}
                  <tr>
                    <td class="py-1.5 pr-4 font-mono text-xs">{day.date}</td>
                    <td class="py-1.5 pr-4 text-right">{count(sum(day.tokens))}</td>
                    <td class="text-fg-muted py-1.5 pr-4 text-right">{count(day.tokens.input)}</td>
                    <td class="text-fg-muted py-1.5 pr-4 text-right">{count(day.tokens.output)}</td>
                    <td class="text-fg-muted py-1.5 pr-4 text-right">{count(day.messages)}</td>
                    <td class="text-fg-muted py-1.5 text-right">{count(day.sessions)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else}
          <DayBars days={usage.data.days} />
        {/if}
      </div>
    </Section>

    <Section title="By model" count={usage.data.models.length} description="Which models answered. Background requests can use a different model from the one you chose.">
      {#each usage.data.models as model (model.model)}
        {const value = $derived(sum(model.tokens))}
        <div class="px-row-x grid grid-cols-[minmax(0,14rem)_minmax(1rem,1fr)_auto] items-center gap-4 py-3">
          <code class="text-fg truncate text-xs" title={model.model}>{model.model}</code>
          <div class="bg-sunken h-2 rounded-r-[4px]" aria-hidden="true">
            <div class="bg-fg-icon forced-color-adjust-none h-full rounded-r-[4px]" style:width={`max(2px, ${(value / modelPeak) * 100}%)`}></div>
          </div>
          <span class="text-fg text-right tabular-nums md:w-40" title={`${count(value)} tokens`}>
            {compact(value)} <span class="text-fg-muted text-xs">in {count(model.messages)} responses</span>
          </span>
        </div>
      {/each}
    </Section>

    <Section title="By project" count={usage.data.projects.length} description="Grouped by the folder each session ran in.">
      {#each usage.data.projects as project (project.path)}
        {const name = $derived(project.path ? projectName(project.path, projects.data) : undefined)}
        <div class="px-row-x flex flex-wrap items-center gap-x-4 gap-y-1 py-3">
          <span class="flex min-w-0 flex-1 basis-40 items-baseline gap-x-2">
            {#if name}<span class="text-fg truncate font-medium">{name}</span>{/if}
            <code class={["min-w-0 truncate text-xs", name ? "text-fg-muted" : "text-fg"]} title={project.path}>{project.path || "(unknown folder)"}</code>
          </span>
          <span class="text-fg-muted text-xs tabular-nums">{count(project.sessions)} {project.sessions === 1 ? "session" : "sessions"}</span>
          {#if project.recordedCostUsd !== null && project.recordedCostUsd !== undefined}
            <span class="text-fg-muted w-20 text-right text-xs tabular-nums" title="Claude Code's own estimate at list price. Not a bill.">~{money.format(project.recordedCostUsd)}</span>
          {/if}
          <span class="text-fg w-20 text-right font-medium tabular-nums" title={`${count(sum(project.tokens))} tokens`}>{compact(sum(project.tokens))}</span>
        </div>
      {/each}
    </Section>

    <Section title="About these figures" plain>
      <ul class="text-fg-muted px-row-x flex list-disc flex-col gap-1.5 text-xs [&>li]:ml-4">
        {#each usage.data.notes as note (note)}<li><CodeText text={note} /></li>{/each}
        <li>
          Read {count(usage.data.filesRead)} session {usage.data.filesRead === 1 ? "file" : "files"}. Only token counts, dates, model names and folders are read; conversation
          content is not.
        </li>
      </ul>
    </Section>
  {/if}
</Page>
