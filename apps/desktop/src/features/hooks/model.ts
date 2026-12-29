/**
 * Changes to the list of hooks for one event.
 *
 * In a settings file an event holds a list of groups; a group has an
 * optional matcher and a list of handlers. These functions return the new
 * list for the event and never touch what they were given. Keys this app
 * does not know, on a group or on a handler, are carried along unchanged.
 */
import type { JsonValue } from "@/lib/ipc";

export type Handler = Record<string, JsonValue>;

/** The kinds of handler the form can fill in. Others are shown, and edited as JSON. */
export const HANDLER_KINDS = ["command", "prompt", "http"] as const;
export type HandlerKind = (typeof HANDLER_KINDS)[number];

/** The key that holds what a handler of each kind runs. */
const BODY_KEY: Record<HandlerKind, string> = { command: "command", prompt: "prompt", http: "url" };

/** What the form collects for one hook. */
export interface HookDraft {
  matcher: string;
  kind: HandlerKind;
  /** The command, the prompt or the address. */
  text: string;
  /** Seconds; null leaves the default. */
  timeout: number | null;
}

/** Where a handler sits in its event's list. */
export interface HookPosition {
  groupIndex: number;
  handlerIndex: number;
}

export function isRecord(value: unknown): value is Record<string, JsonValue> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function handlersOf(group: JsonValue | undefined): JsonValue[] | null {
  return isRecord(group) && Array.isArray(group.hooks) ? group.hooks : null;
}

function matcherOf(group: JsonValue | undefined): string {
  return isRecord(group) && typeof group.matcher === "string" ? group.matcher : "";
}

/** True when the form can show this handler without losing anything it cannot express. */
export function isEditable(handler: Handler): boolean {
  return HANDLER_KINDS.some((kind) => handler.type === kind && typeof handler[BODY_KEY[kind]] === "string");
}

/** The form's view of an existing handler, or null when the form cannot represent it. */
export function draftOf(matcher: string, handler: Handler): HookDraft | null {
  const kind = HANDLER_KINDS.find((candidate) => handler.type === candidate);
  if (!kind) return null;
  const text = handler[BODY_KEY[kind]];
  if (typeof text !== "string") return null;
  return { matcher, kind, text, timeout: typeof handler.timeout === "number" ? handler.timeout : null };
}

/** A handler from the form. With `base`, keys the form does not show are kept. */
export function handlerFrom(draft: HookDraft, base: Handler = {}): Handler {
  const handler: Handler = { ...base, type: draft.kind };
  for (const kind of HANDLER_KINDS) {
    if (kind !== draft.kind) delete handler[BODY_KEY[kind]];
  }
  handler[BODY_KEY[draft.kind]] = draft.text.trim();
  if (draft.timeout !== null && Number.isFinite(draft.timeout) && draft.timeout > 0) handler.timeout = draft.timeout;
  else delete handler.timeout;
  return handler;
}

function groupFor(matcher: string, handler: Handler): JsonValue {
  const trimmed = matcher.trim();
  return trimmed ? { matcher: trimmed, hooks: [handler] } : { hooks: [handler] };
}

/**
 * Where a handler is now, in a list that another program may have changed:
 * in its old place if that still holds it, else wherever the same handler
 * with the same matcher is. Null when it was changed or removed.
 */
export function locateHook(groups: readonly JsonValue[], was: HookPosition & { matcher: string; handler: Handler }): HookPosition | null {
  const wanted = JSON.stringify(was.handler);
  const holds = (at: HookPosition) => matcherOf(groups[at.groupIndex]) === was.matcher && JSON.stringify(handlersOf(groups[at.groupIndex])?.[at.handlerIndex]) === wanted;
  if (holds(was)) return { groupIndex: was.groupIndex, handlerIndex: was.handlerIndex };
  for (const [groupIndex, group] of groups.entries()) {
    for (const handlerIndex of (handlersOf(group) ?? []).keys()) {
      if (holds({ groupIndex, handlerIndex })) return { groupIndex, handlerIndex };
    }
  }
  return null;
}

/** The event's list with one more hook, in a group of its own. */
export function appendHook(groups: readonly JsonValue[], draft: HookDraft, base?: Handler): JsonValue[] {
  return [...groups, groupFor(draft.matcher, handlerFrom(draft, base))];
}

/** The event's list without one handler. A group left with no handlers goes too. */
export function removeHook(groups: readonly JsonValue[], at: HookPosition): JsonValue[] {
  return groups
    .map((group, index) => {
      const handlers = handlersOf(group);
      if (index !== at.groupIndex || !handlers || !isRecord(group)) return group;
      return { ...group, hooks: handlers.filter((_, handlerIndex) => handlerIndex !== at.handlerIndex) };
    })
    .filter((group) => {
      const handlers = handlersOf(group);
      return handlers === null || handlers.length > 0;
    });
}

/**
 * The event's list with one handler changed. When only that handler uses
 * its group, or the matcher is unchanged, it is changed in place. When the
 * matcher changes and the group holds other handlers, the handler leaves
 * the group for one of its own, so the others keep their matcher.
 */
export function replaceHook(groups: readonly JsonValue[], at: HookPosition, draft: HookDraft): JsonValue[] {
  const group = groups[at.groupIndex];
  const handlers = handlersOf(group);
  const current = handlers?.[at.handlerIndex];
  if (!handlers || !isRecord(group) || !isRecord(current)) return [...groups];

  const handler = handlerFrom(draft, current);
  const matcher = draft.matcher.trim();
  if (matcher === matcherOf(group)) {
    return groups.map((item, index) => (index === at.groupIndex ? { ...group, hooks: handlers.map((existing, handlerIndex) => (handlerIndex === at.handlerIndex ? handler : existing)) } : item));
  }
  if (handlers.length === 1) {
    const { matcher: _old, ...rest } = group;
    const moved: Record<string, JsonValue> = matcher ? { ...rest, matcher, hooks: [handler] } : { ...rest, hooks: [handler] };
    return groups.map((item, index) => (index === at.groupIndex ? moved : item));
  }
  return [...removeHook(groups, at), groupFor(matcher, handler)];
}

/** The kinds of hook the app can describe, in words. */
export const typeLabels: Record<HandlerKind, string> = { command: "Shell command", prompt: "Prompt for Claude", http: "Web request" };

/** A handler's `type` in words; one the app cannot describe keeps its own name. */
export function kindWord(type: unknown): string {
  return typeof type === "string" && type !== "" ? (typeLabels[type as HandlerKind] ?? type) : "Unknown type";
}

/**
 * What to say under the chosen moment. A sentence that only repeats its plain
 * title ("Hooks that run before tool calls") is left out, with any bare
 * address; what else there is to know stays.
 */
export function eventHint(description: string | undefined, titled: boolean): string {
  if (!description) return "";
  if (!titled) return description;
  return description
    .replace(/^(UNDOCUMENTED\.\s*)?Hooks that .*?(\.\s+(?=[A-Z])|\.?$)/s, "")
    .replace(/\s*See https?:\/\/\S+/g, "")
    .trim();
}

/**
 * What a matcher names, in words: `Edit|Write` reads as "Edit or Write". Null
 * when it names everything. A pattern that is more than a list of names is
 * shown as it is written, so that its meaning is not changed.
 */
export function matcherWords(matcher: string): string | null {
  if (matcher === "" || matcher === "*") return null;
  const names = matcher.split("|");
  if (names.length === 1 || !names.every((name) => /^[\w.*:-]+$/.test(name))) return matcher;
  return `${names.slice(0, -1).join(", ")} or ${names.at(-1)}`;
}

/** A hook as the title of its row: what runs, and for what. */
export function hookTitle(kind: string, matcher: string): string {
  const which = matcherWords(matcher);
  // A kind the form does not know goes by its own name, begun with a capital.
  const name = kind.charAt(0).toUpperCase() + kind.slice(1);
  return which === null ? `${name}, every time` : `${name} for ${which}`;
}
