<!--
  Tokens per day as thin bars. One series, so one colour and no legend:
  the heading names it. Hovering or focusing a day shows its figures, and
  the same data is available as a table.
-->
<script lang="ts">
  import { cn } from "@/lib/cn";
  import type { UsageDay } from "@/lib/ipc";
  import { compact, count } from "@/lib/format";

  let { days }: { days: readonly UsageDay[] } = $props();

  const total = (day: UsageDay) => day.tokens.input + day.tokens.output + day.tokens.cacheRead + day.tokens.cacheWrite;
  const peak = $derived(Math.max(1, ...days.map(total)));
  // A round number at or above the peak, so the top gridline has a clean label.
  const ceiling = $derived.by(() => {
    const magnitude = 10 ** Math.floor(Math.log10(peak));
    return [1, 2, 2.5, 5, 10].map((step) => step * magnitude).find((value) => value >= peak) ?? peak;
  });

  let active = $state<number | null>(null);
  const shown = $derived(active === null ? null : (days[active] ?? null));

  const dayFormat = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", timeZone: "UTC" });
  const longFormat = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "long", timeZone: "UTC" });
  const label = (date: string, format = dayFormat) => format.format(new Date(`${date}T00:00:00Z`));

  // Label a handful of days: first, last and evenly spaced ones between.
  const labelled = $derived.by(() => {
    const wanted = Math.min(days.length, 6);
    if (wanted <= 1) return new Set([0]);
    return new Set(Array.from({ length: wanted }, (_, index) => Math.round((index * (days.length - 1)) / (wanted - 1))));
  });

  function onkeydown(event: KeyboardEvent, index: number) {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const next = Math.min(days.length - 1, Math.max(0, index + step));
    (event.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLElement>("[data-day]")[next]?.focus();
  }
</script>

<!-- A narrow gutter: the figures start on the card's inset, and 30 days keep 24 px each to point at. -->
<div class="relative pt-2 pl-7.5">
  <!-- Gridlines and their labels sit behind the bars and stay quiet. -->
  <div class="pointer-events-none absolute inset-x-0 top-2 h-44" aria-hidden="true">
    {#each [1, 0.5, 0] as fraction (fraction)}
      <div class="absolute inset-x-0 flex items-center" style:top={`${(1 - fraction) * 100}%`}>
        <span class="text-fg-subtle w-7.5 -translate-y-1/2 text-xs whitespace-nowrap tabular-nums">{fraction === 0 ? "0" : compact(ceiling * fraction)}</span>
        <span class={cn("h-px flex-1", fraction === 0 ? "bg-line-strong" : "bg-line-subtle")}></span>
      </div>
    {/each}
  </div>

  <div class="relative flex h-44 items-end gap-0.5" role="group" aria-label="Tokens per day. Use the arrow keys to move between days.">
    {#each days as day, index (day.date)}
      {const value = $derived(total(day))}
      <!-- The whole column is the target, so thin bars are easy to hit. -->
      <button
        type="button"
        data-day
        class="group flex h-full min-w-0 flex-1 items-end justify-center outline-none"
        aria-label={`${label(day.date, longFormat)}: ${count(value)} tokens in ${day.messages} responses`}
        onmouseenter={() => (active = index)}
        onmouseleave={() => (active = null)}
        onfocus={() => (active = index)}
        onblur={() => (active = null)}
        onkeydown={(event) => onkeydown(event, index)}
      >
        <span
          class={cn(
            "forced-color-adjust-none w-full max-w-6 rounded-t-[4px] transition-colors",
            value === 0 ? "bg-line-strong" : active === index ? "bg-fg" : "bg-fg-icon",
            "group-focus-visible:outline-focus group-focus-visible:outline-2 group-focus-visible:outline-offset-2",
          )}
          style:height={value === 0 ? "1px" : `max(2px, ${(value / ceiling) * 100}%)`}
        ></span>
      </button>
    {/each}

    {#if shown && active !== null}
      {const leftPercent = $derived(((active + 0.5) / days.length) * 100)}
      <div
        class="bg-raised text-fg shadow-floating rounded-control pointer-events-none absolute bottom-full z-10 mb-1 w-56 border-[length:var(--border-w)] p-3 text-xs"
        style:left={`clamp(0%, calc(${leftPercent}% - 7rem), calc(100% - 14rem))`}
        role="status"
      >
        <div class="font-medium">{label(shown.date, longFormat)}</div>
        <div class="mt-1 text-lg font-semibold tabular-nums">{count(total(shown))} <span class="text-fg-muted text-xs font-normal">tokens</span></div>
        <dl class="text-fg-muted mt-2 grid grid-cols-[1fr_auto] gap-x-3 gap-y-0.5 tabular-nums">
          <dt>Input</dt><dd class="text-fg text-right">{count(shown.tokens.input)}</dd>
          <dt>Output</dt><dd class="text-fg text-right">{count(shown.tokens.output)}</dd>
          <dt>Read from cache</dt><dd class="text-fg text-right">{count(shown.tokens.cacheRead)}</dd>
          <dt>Written to cache</dt><dd class="text-fg text-right">{count(shown.tokens.cacheWrite)}</dd>
          <dt class="border-line-subtle mt-1 border-t pt-1">Responses</dt><dd class="text-fg border-line-subtle mt-1 border-t pt-1 text-right">{count(shown.messages)}</dd>
          <dt>Sessions</dt><dd class="text-fg text-right">{count(shown.sessions)}</dd>
        </dl>
      </div>
    {/if}
  </div>

  <div class="relative mt-1.5 h-4" aria-hidden="true">
    {#each days as day, index (day.date)}
      {#if labelled.has(index)}
        <span
          class={cn("text-fg-subtle absolute text-xs whitespace-nowrap", index === 0 ? "" : index === days.length - 1 ? "-translate-x-full" : "-translate-x-1/2")}
          style:left={`${index === 0 ? 0 : index === days.length - 1 ? 100 : ((index + 0.5) / days.length) * 100}%`}
        >
          {label(day.date)}
        </span>
      {/if}
    {/each}
  </div>
</div>
