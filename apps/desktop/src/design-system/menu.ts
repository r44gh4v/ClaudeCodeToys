import type { Attachment } from "svelte/attachments";

/**
 * For a menu entry that cannot be chosen but stays reachable with the keyboard,
 * so that its reason is read out:
 *
 *   <DropdownMenuItem {@attach unavailableEntry(off)} closeOnSelect={!off}>
 *
 * The menu primitive writes its own `aria-disabled` over one that is passed to
 * it, so this sets it on the element.
 */
export function unavailableEntry(off: boolean): Attachment | undefined {
  if (!off) return undefined;
  return (entry) => {
    entry.setAttribute("aria-disabled", "true");
    return () => entry.setAttribute("aria-disabled", "false");
  };
}
