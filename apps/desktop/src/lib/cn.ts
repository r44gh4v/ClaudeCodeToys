import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

// The named sizes and the caption step of design-system/tokens.css. Without them `text-caption`
// would pass for a colour, and `h-control` would not give way to a later height.
const twMerge = extendTailwindMerge({
  extend: {
    theme: {
      spacing: ["icon", "icon-sm", "control", "control-sm", "nav", "row", "field", "state", "detail-label", "detail-label-sm", "detail-row", "list", "row-x", "row-y", "section", "frame", "sidebar", "titlebar"],
      text: ["caption"],
    },
  },
});

/** Joins class names and resolves conflicting Tailwind utilities. */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}

// Prop helpers used by the vendored components.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type WithoutChild<T> = T extends { child?: any } ? Omit<T, "child"> : T;
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type WithoutChildren<T> = T extends { children?: any } ? Omit<T, "children"> : T;
export type WithoutChildrenOrChild<T> = WithoutChildren<WithoutChild<T>>;
export type WithElementRef<T, U extends HTMLElement = HTMLElement> = T & { ref?: U | null };
