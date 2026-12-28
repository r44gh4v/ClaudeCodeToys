<!-- Shows the output of a Claude Code command while it runs. Rendered once in the shell. -->
<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import { Button, CopyButton, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/design-system";
  import { cn } from "@/lib/cn";
  import { returnFocus } from "@/lib/focus-return";
  import { runner } from "@/stores/runner.svelte";

  const run = $derived(runner.current);
  const running = $derived(run?.status === "running");

  // A command is left only by cancelling it or letting it finish.
  function keepOpen(event: Event) {
    if (running) event.preventDefault();
  }
  let log = $state<HTMLElement | null>(null);

  // Keep the newest output in view.
  $effect(() => {
    void run?.lines.length;
    if (log) log.scrollTop = log.scrollHeight;
  });
</script>

<Dialog
  open={run !== null}
  onOpenChange={(open) => {
    if (!open) runner.dismiss();
  }}
>
  {#if run}
    <DialogContent class="flex max-h-[80vh] flex-col gap-4 sm:max-w-[42rem]" showCloseButton={!running} onEscapeKeydown={keepOpen} onInteractOutside={keepOpen} onCloseAutoFocus={(event) => returnFocus(event, runner.busy)}>
      <DialogHeader>
        <DialogTitle class="flex items-center gap-2">
          {#if run.status === "running"}
            <LoaderCircle class="text-fg-muted size-4 animate-spin" />
          {:else if run.status === "succeeded"}
            <CircleCheck class="text-success size-4" />
          {:else}
            <CircleAlert class="text-danger size-4" />
          {/if}
          {run.title}
        </DialogTitle>
        <DialogDescription>
          <code class="text-xs break-all">{run.commandLine}</code>
        </DialogDescription>
      </DialogHeader>

      <div
        bind:this={log}
        role="log"
        aria-live="polite"
        aria-label="Command output"
        class="bg-sunken rounded-control min-h-24 flex-1 overflow-auto border p-3 font-mono text-xs leading-5"
      >
        {#if run.lines.length === 0}
          <span class="text-fg-subtle">{run.status === "running" ? "Waiting for output…" : "The command printed nothing."}</span>
        {/if}
        {#each run.lines as line, index (index)}
          <div class={cn("break-words whitespace-pre-wrap", line.stream === "err" ? "text-warning-fg" : "text-fg")}>{line.text}</div>
        {/each}
      </div>

      {#if run.status === "failed"}
        <p class="text-danger-fg" role="alert">
          {run.error ?? `The command exited with code ${run.exitCode ?? "unknown"}. Its output above explains why.`}
        </p>
      {/if}

      <DialogFooter>
        <CopyButton text={run.lines.map((line) => line.text).join("\n")} label="Copy output" variant="outline" size="default" />
        <!--
          One button that changes, so that focus stays on it when the command ends. While it is
          stopping it is only marked as unavailable: a disabled button would drop the focus.
        -->
        <Button
          variant={running && run.id ? "outline" : "default"}
          disabled={running && !run.id}
          aria-disabled={running && run.cancelling}
          onclick={() => (running ? void runner.cancel() : runner.dismiss())}
        >
          {#if !running}Close{:else if !run.id}Running…{:else if run.cancelling}Stopping…{:else}Cancel command{/if}
        </Button>
      </DialogFooter>
    </DialogContent>
  {/if}
</Dialog>
