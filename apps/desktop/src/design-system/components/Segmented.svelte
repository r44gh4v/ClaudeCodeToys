<script lang="ts" generics="T extends string">
  import { cn } from "@/lib/cn";
  import { radioKeys } from "@/lib/radio-keys";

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
    const enabled = options.filter((option) => !option.disabled).map((option) => option.value);
    radioKeys(event, enabled, value, onchange);
  }
</script>

<div
  role="radiogroup"
  aria-label={label}
  tabindex="-1"
  {onkeydown}
  class={cn("bg-sunken rounded-control inline-flex gap-0.5 p-0.5", className)}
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
        "rounded-sm px-2.5 font-medium whitespace-nowrap transition-colors select-none disabled:opacity-45",
        size === "sm" ? "h-6 text-xs" : "h-7",
        selected ? "bg-raised text-fg shadow-raised" : "text-fg-muted hover:text-fg",
      )}
    >
      {option.label}
    </button>
  {/each}
</div>
