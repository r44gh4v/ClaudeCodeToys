<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, Input, Label, Notice, Segmented } from "@/design-system";
  import { useCommand } from "@/lib/query";
  import { changes } from "@/stores/changes.svelte";
  import { drafts } from "@/stores/drafts.svelte";
  import { type RuleTarget, lists, ruleEdits } from "./rules";

  interface Props {
    /** The rule as it stood when the dialog was opened, and where. */
    target: RuleTarget;
    /** The revision the file has now: another one means the rule may have moved. */
    revision: string | null;
    onclose: () => void;
  }

  let { target, revision, onclose }: Props = $props();

  // One rule per dialog: the page builds a new one for the next.
  const start = untrack(() => target);
  // A rule that holds a credential is not put into the box while it is masked.
  const prefilled = start.masked ? "" : start.rule;
  let text = $state(prefilled);
  let list = $state(start.list);

  const typed = $derived(text.trim());
  const retyped = $derived(typed !== prefilled.trim());
  // An empty box keeps a masked rule; anywhere else there has to be a rule.
  const rule = $derived(start.masked && typed === "" ? start.rule : retyped ? typed : start.rule);
  const unchanged = $derived(rule === start.rule && list === start.list);
  const alreadyThere = $derived(!unchanged && start.rules[list].some((other, index) => other === rule && !(list === start.list && index === start.index)));
  const moved = $derived(revision !== start.revision);
  const listName = (value: typeof list) => lists.find((item) => item.list === value)?.title ?? value;

  let explained = $state("");
  $effect(() => {
    // Only what was typed, or a rule that is shown anyway, is explained.
    const current = typed;
    const timer = setTimeout(() => (explained = current), 200);
    return () => clearTimeout(timer);
  });
  const report = useCommand("permissions_explain", () => ({ rules: [{ rule: explained, list }] }), { enabled: () => explained !== "", staleTime: Infinity });
  const preview = $derived(explained !== "" && explained === typed ? report.data?.[0] : undefined);
  const invalid = $derived(retyped && preview?.analysis.valid === false);

  let saving = $state(false);
  const blocked = $derived(saving || changes.busy || moved || unchanged || alreadyThere || invalid || (!start.masked && typed === ""));

  const guard = {
    dirty: () => text !== prefilled || list !== start.list,
    label: () => "the rule you were changing",
    discard: () => onclose(),
  };
  onMount(() => drafts.guard(guard));

  // Escape or a click beside a dialog is easy to do by accident.
  async function close() {
    if (await drafts.confirmClose(guard)) onclose();
  }

  function summary(): string {
    // The summary stays on screen and in History, so it never names a rule that holds a credential.
    if (start.secret) return `Changed ${start.list === "deny" ? "a" : "an"} ${start.list} rule that holds a credential`;
    if (rule === start.rule) return `Moved the rule ${rule} from ${start.list} to ${list}`;
    if (list === start.list) return `Changed the ${list} rule ${start.rule} to ${rule}`;
    return `Changed the ${start.list} rule ${start.rule} to the ${list} rule ${rule}`;
  }

  async function save() {
    if (blocked) return;
    saving = true;
    const saved = await changes.apply(
      { file: start.file, baseRevision: start.revision, change: { kind: "jsonEdits", edits: ruleEdits(start, list, rule) } },
      { feature: "permissions", summary: summary() },
    );
    saving = false;
    if (saved) onclose();
  }
</script>

<Dialog bind:open={() => true, (open) => !open && void close()}>
  <DialogContent class="flex max-h-[88vh] flex-col sm:max-w-xl">
    <!-- The dialog itself scrolls: the footer reaches its edges, which inside a scrolling form needs sideways scrolling. -->
    <form
      class="flex flex-col gap-4"
      onsubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <DialogHeader>
        <DialogTitle>Change a rule</DialogTitle>
        <DialogDescription>Change what the rule says, which list it is in, or both. A rule that stays in its list keeps its place.</DialogDescription>
      </DialogHeader>

      <Segmented label="What the rule does" value={list} options={lists.map(({ list: value, choice }) => ({ value, label: choice }))} onchange={(next) => (list = next)} />

      <div class="flex flex-col gap-1.5">
        <Label for="changed-rule">Rule</Label>
        <Input
          id="changed-rule"
          bind:value={text}
          spellcheck={false}
          autocomplete="off"
          class="font-mono text-xs"
          placeholder={start.masked ? "Leave empty to keep the rule as it is" : undefined}
        />
        {#if start.masked}
          <p class="text-fg-muted text-xs">The rule holds a credential, so it is not filled in. Leave the box empty to keep it, or type the whole new rule.</p>
        {/if}
      </div>

      <div aria-live="polite" class="flex flex-col gap-2">
        {#if moved && !saving}
          <Notice tone="warning" title="This file changed since you opened the rule">Close this and choose Change again, so the right rule is changed.</Notice>
        {/if}
        {#if alreadyThere}
          <Notice tone="warning" title="That rule is already there">“{listName(list)}” has this rule already. Remove the one you do not want instead.</Notice>
        {/if}
        {#if preview}
          <div class="bg-sunken rounded-control px-3 py-2">
            <p class="text-fg">{preview.explanation}</p>
            {#each preview.analysis.notes as note (note)}<p class="text-fg-muted mt-1 text-xs">{note}</p>{/each}
          </div>
        {/if}
      </div>

      <DialogFooter>
        <Button type="button" variant="outline" onclick={onclose}>Cancel</Button>
        <Button type="submit" disabled={blocked}>Save change</Button>
      </DialogFooter>
    </form>
  </DialogContent>
</Dialog>
