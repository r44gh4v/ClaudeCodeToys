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

function parse(hash: string): Location {
  const raw = hash.replace(/^#\/?/, "");
  const [pathPart = "", queryPart = ""] = raw.split("?");
  const segments = pathPart.split("/").filter(Boolean).map(decodeURIComponent);
  const query: Record<string, string> = {};
  for (const [key, value] of new URLSearchParams(queryPart)) query[key] = value;
  return { path: segments[0] ?? "", rest: segments.slice(1), query };
}

function format(path: string, query?: Record<string, string | undefined>): string {
  const clean = path.replace(/^\/+/, "");
  const kept = Object.entries(query ?? {}).filter((entry): entry is [string, string] => entry[1] !== undefined && entry[1] !== "");
  const search = new URLSearchParams(kept).toString();
  return `#/${clean}${search ? `?${search}` : ""}`;
}

class Router {
  location = $state<Location>(parse(typeof window === "undefined" ? "" : window.location.hash));

  constructor() {
    if (typeof window !== "undefined") {
      window.addEventListener("hashchange", () => {
        this.location = parse(window.location.hash);
      });
    }
  }

  navigate(path: string, query?: Record<string, string | undefined>): void {
    window.location.hash = format(path, query);
  }

  /** Changes the query without adding a history entry. */
  replaceQuery(query: Record<string, string | undefined>): void {
    const target = format([this.location.path, ...this.location.rest].join("/"), { ...this.location.query, ...query });
    history.replaceState(null, "", target);
    this.location = parse(target);
  }

  href(path: string, query?: Record<string, string | undefined>): string {
    return format(path, query);
  }
}

export const router = new Router();
