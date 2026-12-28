/**
 * Checks that keep the documents honest, cheap enough to run on every change:
 *
 * - a relative link in a Markdown file leads to a file that exists, and to a heading that
 *   exists when it names one;
 * - a name the user guide writes in bold is a page, button or label of the interface.
 *
 * Addresses on the web are not looked at: that would need the network.
 */
import { posix } from "node:path";

/** Markdown without its fenced blocks and code spans, where brackets and stars are not Markdown. */
export function prose(markdown) {
  return withoutFences(markdown).replace(/(`+)[\s\S]*?\1/g, "``");
}

function withoutFences(markdown) {
  let fence = null;
  return markdown
    .split("\n")
    .map((line) => {
      const marker = line.match(/^\s*(```+|~~~+)/)?.[1];
      if (fence === null && marker) {
        fence = marker;
        return "";
      }
      if (fence === null) return line;
      if (marker?.startsWith(fence)) fence = null;
      return "";
    })
    .join("\n");
}

/** The targets of the links and images in a Markdown file. */
export function linkTargets(markdown) {
  const text = prose(markdown);
  const inline = text.matchAll(/\]\(\s*<?([^()<>\s]*(?:\([^()\s]*\))?[^()<>\s]*)>?(?:\s+"[^"]*")?\s*\)/g);
  const defined = text.matchAll(/^\s*\[[^\]]+\]:\s+<?([^<>\s]+)>?/gm);
  return [...inline, ...defined].map((match) => match[1]).filter(Boolean);
}

/** The anchors the headings of a Markdown file get, the way GitHub names them. */
export function anchors(markdown) {
  const found = new Set();
  const seen = new Map();
  for (const line of withoutFences(markdown).split("\n")) {
    const heading = line.match(/^#{1,6}\s+(.*?)\s*#*\s*$/)?.[1];
    if (heading === undefined) continue;
    const slug = heading
      .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
      .toLowerCase()
      .replace(/[^\p{L}\p{N}\s_-]/gu, "")
      .replace(/\s/g, "-");
    const times = seen.get(slug) ?? 0;
    seen.set(slug, times + 1);
    found.add(times === 0 ? slug : `${slug}-${times}`);
  }
  return found;
}

/**
 * The relative links that lead nowhere. `files` maps a path from the repository root, with
 * forward slashes, to the text of each Markdown file; `exists` answers for any path.
 */
export function brokenLinks(files, exists) {
  const problems = [];
  for (const [file, markdown] of files) {
    for (const target of linkTargets(markdown)) {
      if (/^[a-z][a-z0-9+.-]*:/i.test(target)) continue;
      const [path, anchor] = target.split("#");
      const resolved = path === "" ? file : posix.join(posix.dirname(file), decodeURIComponent(path)).replace(/\/$/, "");
      if (resolved.startsWith("..") || !exists(resolved)) problems.push(`${file}: ${target} (no such file)`);
      else if (anchor !== undefined && files.has(resolved) && !anchors(files.get(resolved)).has(anchor)) problems.push(`${file}: ${target} (no such heading)`);
    }
  }
  return problems;
}

/** What a Markdown file writes in bold. */
export function boldNames(markdown) {
  return [...prose(markdown).matchAll(/\*\*([^*]+?)\*\*/g)].map((match) => match[1].replace(/\s+/g, " ").trim());
}

/** A label as it is compared: an ellipsis says a dialog follows and is no part of the name. */
const label = (text) => text.replace(/\s+/g, " ").trim().replace(/…$/, "").trim();

/**
 * Everything the interface's source could put on screen: text between tags and quoted strings.
 * Comments are left out, so that a name only mentioned in one does not count.
 */
export function interfaceStrings(sources) {
  const found = new Set();
  const add = (text) => found.add(label(text));
  for (const source of sources) {
    const code = source.replace(/<!--[\s\S]*?-->/g, " ").replace(/\/\*[\s\S]*?\*\//g, " ").replace(/^\s*\/\/.*$/gm, " ");
    // One pass for each kind of quote, so that an apostrophe in a sentence does not hide
    // the strings after it.
    for (const quoted of [/"((?:[^"\\\n]|\\.)*)"/g, /'((?:[^'\\\n]|\\.)*)'/g, /`((?:[^`\\]|\\.)*)`/g]) {
      for (const match of code.matchAll(quoted)) add(match[1].replace(/\\(["'\\])/g, "$1"));
    }
    // A page of documents builds these two buttons from the kind of thing it lists.
    for (const match of code.matchAll(/\bnoun: "([^"\n]+)"/g)) [`New ${match[1]}`, `Create ${match[1]}`].forEach(add);
    for (const match of code.matchAll(/(?<=[>}])[^<>{}"=;]+(?=[<{])/g)) add(match[0]);
  }
  found.delete("");
  return found;
}

/** The names written in bold that the interface does not have. */
export function unknownNames(files, strings) {
  return [...files].flatMap(([file, markdown]) => boldNames(markdown).filter((name) => !strings.has(label(name))).map((name) => `${file}: **${name}**`));
}
