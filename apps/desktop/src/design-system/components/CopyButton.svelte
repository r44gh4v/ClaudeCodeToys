<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Copy from "@lucide/svelte/icons/copy";
  import { Button, type ButtonSize, type ButtonVariant } from "../vendor/ui/button";

  interface Props {
    /** The text to copy. */
    text: string;
    /** Visible label. Without it the button shows only an icon. */
    label?: string;
    /** Accessible name when there is no visible label. */
    ariaLabel?: string;
    variant?: ButtonVariant;
    size?: ButtonSize;
    disabled?: boolean;
  }

  let { text, label, ariaLabel = "Copy", variant = "ghost", size, disabled = false }: Props = $props();
  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      clearTimeout(timer);
      timer = setTimeout(() => (copied = false), 1600);
    } catch {
      copied = false;
    }
  }
</script>

<Button {variant} size={size ?? (label ? "sm" : "icon-sm")} aria-label={label ? undefined : ariaLabel} {disabled} onclick={copy}>
  {#if copied}<Check class="text-success" />{:else}<Copy />{/if}
  {#if label}{copied ? "Copied" : label}{/if}
  <span class="sr-only" aria-live="polite">{copied ? "Copied to clipboard" : ""}</span>
</Button>
