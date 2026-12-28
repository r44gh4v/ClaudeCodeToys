/**
 * A small hash router. The app is a single window with a flat set of
 * pages, so a full routing library would add weight without benefit.
 * Locations look like `#/settings?key=model`.
 */

export interface Location {
  /** Path without the leading slash, e.g. `settings`. Empty for the home page. */
  path: string;
  /** Segments after the first, e.g. `["review-pr"]` for `#/skills/review-pr`. */
  rest: string[];
  query: Record<string, string>;
}

/**
 * Pages that are now sections of the app's Settings page, each with the
 * section its old address opens unless the address names one.
 */
const MOVED: Readonly<Record<string, string>> = { appearance: "appearance", preferences: "general" };

function parse(hash: string): Location {
  const raw = hash.replace(/^#\/?/, "");
  const [pathPart = "", queryPart = ""] = raw.split("?");
  const segments = pathPart.split("/").filter(Boolean).map(decodeURIComponent);
  // `fromEntries` defines each name as an entry, `__proto__` included.
  const query = Object.fromEntries(new URLSearchParams(queryPart));
  const path = segments[0] ?? "";
  if (Object.hasOwn(MOVED, path)) return { path: "app", rest: [], query: { section: MOVED[path]!, ...query } };
  return { path, rest: segments.slice(1), query };
}

function format(path: string, query?: Record<string, string | undefined>): string {
  const clean = path.replace(/^\/+/, "");
  const kept = Object.entries(query ?? {}).filter((entry): entry is [string, string] => entry[1] !== undefined && entry[1] !== "");
  const search = new URLSearchParams(kept).toString();
  return `#/${clean}${search ? `?${search}` : ""}`;
}

/** Query parameters that choose what is open, as opposed to how it is shown. */
const PLACE_KEYS = ["id", "file", "scope", "view", "edit"];

/** Whether moving from one location to another closes what was open. */
function leaves(from: Location, to: Location): boolean {
  if (from.path !== to.path || from.rest.join("/") !== to.rest.join("/")) return true;
  return PLACE_KEYS.some((key) => from.query[key] !== to.query[key]);
}

export interface Blocker {
  /** Whether something on screen would be lost by leaving it. */
  blocks(): boolean;
  /** Asks the user; true means go. */
  confirm(): Promise<boolean>;
}

class Router {
  location = $state<Location>(parse(typeof window === "undefined" ? "" : window.location.hash));
  blocker: Blocker | null = null;

  constructor() {
    if (typeof window !== "undefined") {
      // Links, the back button and `navigate` all arrive here.
      window.addEventListener("hashchange", () => {
        const next = parse(window.location.hash);
        if (!this.blocker?.blocks() || !leaves(this.location, next)) {
          this.location = next;
          return;
        }
        const wanted = window.location.hash;
        const here = format([this.location.path, ...this.location.rest].join("/"), this.location.query);
        history.replaceState(null, "", here);
        void this.blocker.confirm().then((go) => {
          if (!go) return;
          history.replaceState(null, "", wanted);
          this.location = parse(wanted);
        });
      });
    }
  }

  navigate(path: string, query?: Record<string, string | undefined>): void {
    window.location.hash = format(path, query);
  }

  /**
   * Changes the query without adding a history entry. `keepDrafts` is for a
   * change that keeps what was typed, such as following a file just created.
   */
  replaceQuery(query: Record<string, string | undefined>, options: { keepDrafts?: boolean } = {}): void {
    const target = format([this.location.path, ...this.location.rest].join("/"), { ...this.location.query, ...query });
    const apply = () => {
      history.replaceState(null, "", target);
      this.location = parse(target);
    };
    if (options.keepDrafts || !this.blocker?.blocks() || !leaves(this.location, parse(target))) apply();
    else void this.blocker.confirm().then((go) => go && apply());
  }

  href(path: string, query?: Record<string, string | undefined>): string {
    return format(path, query);
  }
}

export const router = new Router();
