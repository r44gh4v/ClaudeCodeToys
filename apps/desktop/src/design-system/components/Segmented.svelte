<script lang="ts" generics="T extends string">
  import { cn } from "@/lib/cn";

  interface Option {
    value: T;
    label: string;
    /** Explanation shown on hover. */
    title?: string;
    disabled?: boolean;
  }

  interface Props {
    value: T;
    options: readonly Option[];
    /** Accessible name of the group. */
    label: string;
    onchange: (value: T) => void;
    size?: "sm" | "md";
    class?: string;
  }

  let { value, options, label, onchange, size = "md", class: className }: Props = $props();

  function onkeydown(event: KeyboardEvent) {
    const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const enabled = options.filter((option) => !option.disabled);
    const index = enabled.findIndex((option) => option.value === value);
    const next = enabled[(index + step + enabled.length) % enabled.length];
    if (!next) return;
    onchange(next.value);
    const group = event.currentTarget as HTMLElement;
    queueMicrotask(() => group.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
  }
</script>

<div
  role="radiogroup"
  aria-label={label}
  tabindex="-1"
  {onkeydown}
  class={cn("bg-sunken rounded-control inline-flex w-fit max-w-full gap-0.5 border-[length:var(--border-w)] p-0.5", className)}
>
  {#each options as option (option.value)}
    {const selected = $derived(option.value === value)}
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      tabindex={selected ? 0 : -1}
      disabled={option.disabled}
      title={option.title}
      onclick={() => onchange(option.value)}
      class={cn(
        "rounded-sm whitespace-nowrap transition-colors select-none disabled:opacity-45",
        size === "sm" ? "h-6 px-2.5 text-xs" : "h-[calc(var(--size-control)-var(--spacing)*1.5)] px-3.25",
        selected
          ? "bg-raised text-fg font-medium shadow-[0_0_0_var(--border-w)_var(--line-strong),var(--control-shadow)]"
          : "text-fg-muted hover:bg-hover hover:text-fg",
      )}
    >
      {option.label}
    </button>
  {/each}
</div>
