// Helpers shared by the release scripts: release-artifacts.mjs, fill-package-manifests.mjs and
// try-installer-in-sandbox.mjs. Everything here takes text or data and returns text or data, so
// release.test.mjs can check it without a build (`pnpm test:scripts`).
//
// The release process these serve is described in docs/distribution/releasing.md.

import { createHash } from "node:crypto";

export const PRODUCT = "ClaudeCodeToys";

/** The files that hold the app's version. Every one must say the same (AGENTS.md, "One version everywhere"). */
export const VERSION_FILES = ["Cargo.toml", "package.json", "apps/desktop/package.json", "apps/desktop/src-tauri/tauri.conf.json"];

const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

/**
 * The string value of `key = "..."` in one table of a TOML file, such as `version` in
 * `[workspace.package]`. Enough for the plain fields of Cargo.toml; not a TOML parser.
 */
export function tomlString(text, table, key) {
  let current = "";
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    const header = /^\[([^\]]+)\]\s*(#.*)?$/.exec(line);
    if (header) {
      current = header[1].trim();
      continue;
    }
    if (current !== table) continue;
    const field = /^([A-Za-z0-9_-]+)\s*=\s*"([^"]*)"/.exec(line);
    if (field && field[1] === key) return field[2];
  }
  return undefined;
}

/** The version each file holds, from the text of those files. */
export function versionsFrom(texts) {
  return {
    "Cargo.toml": tomlString(texts["Cargo.toml"] ?? "", "workspace.package", "version"),
    "package.json": JSON.parse(texts["package.json"] ?? "{}").version,
    "apps/desktop/package.json": JSON.parse(texts["apps/desktop/package.json"] ?? "{}").version,
    "apps/desktop/src-tauri/tauri.conf.json": JSON.parse(texts["apps/desktop/src-tauri/tauri.conf.json"] ?? "{}").version,
  };
}

/**
 * Why these versions cannot be released, as sentences; empty when they can. They must be one
 * valid version, the same in every file, and the same as the tag when there is one.
 */
export function versionProblems(found, tag) {
  const problems = [];
  for (const [file, version] of Object.entries(found)) {
    if (!version) problems.push(`${file} has no version.`);
    else if (!SEMVER.test(version)) problems.push(`${file} has "${version}", which is not a version such as 1.2.3.`);
  }
  const distinct = [...new Set(Object.values(found).filter(Boolean))];
  if (distinct.length > 1) {
    const list = Object.entries(found).map(([file, version]) => `${file} ${version ?? "(none)"}`);
    problems.push(`The versions differ: ${list.join(", ")}. Every channel carries one version, so make them equal.`);
  }
  if (tag && distinct.length === 1 && tag.replace(/^v/, "") !== distinct[0]) {
    problems.push(`The tag ${tag} does not match the version ${distinct[0]}. Tag the release v${distinct[0]}.`);
  }
  return problems;
}

/** Files that say the project has no release yet, and how they say it. */
export const UNRELEASED_TEXTS = {
  "README.md": ["not released", "No release has been published", "No file has been published"],
  "SECURITY.md": ["There is no release yet"],
};

/** The sentences in those files that a published release would make untrue. */
export function unreleasedProblems(texts) {
  return Object.entries(UNRELEASED_TEXTS).flatMap(([file, sentences]) =>
    sentences.filter((sentence) => texts[file].includes(sentence)).map((sentence) => `${file} still says "${sentence}". Write what is true for this release.`),
  );
}

/**
 * A version's notes from a changelog kept in the "Keep a Changelog" layout: the section headed
 * with that version when there is one, otherwise the "Unreleased" section. Null when neither
 * exists. Link definitions that close the file are not part of any section.
 */
export function changelogSection(text, version) {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const headings = [];
  for (const [index, line] of lines.entries()) {
    const heading = /^## +(.+?)\s*$/.exec(line);
    if (heading) headings.push({ index, title: heading[1] });
  }
  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const forVersion = new RegExp(`^\\[?v?${escaped}\\]?(?=\\s|$)`);
  const isUnreleased = (title) => /^\[?unreleased\]?$/i.test(title);
  const chosen = headings.find((heading) => forVersion.test(heading.title)) ?? headings.find((heading) => isUnreleased(heading.title));
  if (!chosen) return null;
  const next = headings.find((heading) => heading.index > chosen.index);
  const body = lines.slice(chosen.index + 1, next ? next.index : lines.length);
  while (body.length > 0 && (/^\[[^\]]+\]:\s*\S+/.test(body.at(-1)) || body.at(-1).trim() === "")) body.pop();
  return { title: chosen.title, unreleased: isUnreleased(chosen.title), body: body.join("\n").trim() };
}

// --- Artifacts ---------------------------------------------------------------

// Tauri names most bundles `Product_version_arch.ext`, and an .rpm `Product-version-release.arch.rpm`.
const BUNDLE_NAME = /^(?<product>.+?)_(?<version>\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)_(?<arch>[0-9A-Za-z_]+?)(?<suffix>-setup\.exe|\.dmg|\.deb)$/;
const RPM_NAME = /^(?<product>.+?)-(?<version>\d+\.\d+\.\d+(?:[-_.~][0-9A-Za-z.]+)?)-\d+\.(?<arch>x86_64|aarch64)(?<suffix>\.rpm)$/;

/**
 * Every file a release publishes, by `platform arch` as in its name: what it is and the Rust
 * targets built into it. The Windows installer and the macOS disk image carry both.
 */
const FILES = {
  "windows -setup.exe": { kind: "Windows installer", targets: ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"] },
  "macos universal.dmg": { kind: "macOS disk image", targets: ["x86_64-apple-darwin", "aarch64-apple-darwin"] },
  "linux amd64.deb": { kind: "Debian and Ubuntu package", targets: ["x86_64-unknown-linux-gnu"] },
  "linux arm64.deb": { kind: "Debian and Ubuntu package", targets: ["aarch64-unknown-linux-gnu"] },
  "linux x86_64.rpm": { kind: "RPM package", targets: ["x86_64-unknown-linux-gnu"] },
  "linux aarch64.rpm": { kind: "RPM package", targets: ["aarch64-unknown-linux-gnu"] },
};

/**
 * What a file made by the Tauri bundler is, and the name it is published under, which adds the
 * platform: `ClaudeCodeToys_1.0.0_universal.dmg` becomes `ClaudeCodeToys_1.0.0_macos_universal.dmg`.
 * The Windows installer is built from the x64 bundle and carries ARM64 too, so its name has no
 * architecture. Null for any other file, or a file of another product or version.
 */
export function describeBundle(fileName, version, product = PRODUCT) {
  const match = BUNDLE_NAME.exec(fileName) ?? RPM_NAME.exec(fileName);
  if (!match || match.groups.product !== product || match.groups.version !== version) return null;
  const { arch, suffix } = match.groups;
  const platform = { "-setup.exe": "windows", ".dmg": "macos", ".deb": "linux", ".rpm": "linux" }[suffix];
  if (suffix === "-setup.exe" && arch !== "x64") return null;
  const file = FILES[suffix === "-setup.exe" ? `${platform} ${suffix}` : `${platform} ${arch}${suffix}`];
  if (!file) return null;
  const name = suffix === "-setup.exe" ? artifactName(version, platform, null, suffix, product) : artifactName(version, platform, arch, suffix, product);
  return { platform, arch: suffix === "-setup.exe" ? null : arch, kind: file.kind, targets: file.targets, name };
}

/** The published name of an artifact, for the manifests that point at one. */
export function artifactName(version, platform, arch, suffix, product = PRODUCT) {
  return arch ? `${product}_${version}_${platform}_${arch}${suffix}` : `${product}_${version}_${platform}${suffix}`;
}

/**
 * The AUR's pkgver for an app version. makepkg refuses a hyphen there, so a pre-release such as
 * 1.1.0-beta.1 becomes 1.1.0_beta.1; the download address keeps the real version.
 */
export function aurPkgver(version) {
  return version.replace(/-/g, "_");
}

/**
 * The Arch recipe (packaging/aur) for one release: the template without its `##` notes, filled,
 * and without the ARM64 lines when the release has no ARM64 package. `debs` maps `amd64` and
 * `arm64` to `{ url, sha256 }`.
 */
export function aurRecipe(template, { version, repository, debs }, where) {
  const text = template
    .split(/\r?\n/)
    .filter((line) => !line.startsWith("##") && (debs.arm64 || !/_aarch64|^\s*arch = aarch64$/.test(line)))
    .join("\n")
    .replace(" 'aarch64'", debs.arm64 ? " 'aarch64'" : "");
  return fillTemplate(
    text,
    { aurPkgver: aurPkgver(version), repository, linuxAmd64DebUrl: debs.amd64.url, linuxAmd64DebSha256: debs.amd64.sha256, linuxArm64DebUrl: debs.arm64?.url, linuxArm64DebSha256: debs.arm64?.sha256 },
    where,
  );
}

/** SHA256SUMS in the format `sha256sum -c` reads, one line per file, in a fixed order. */
export function formatSha256sums(entries) {
  const sorted = [...entries].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  return sorted.map((entry) => `${entry.sha256}  ${entry.name}\n`).join("");
}

/** The checksums in a SHA256SUMS file, by file name. */
export function parseSha256sums(text) {
  const sums = new Map();
  for (const line of text.split(/\r?\n/)) {
    if (line.trim() === "") continue;
    const match = /^([0-9a-fA-F]{64}) [ *](.+)$/.exec(line);
    if (!match) throw new Error(`SHA256SUMS has a line that is not a checksum: ${line}`);
    sums.set(match[2], match[1].toLowerCase());
  }
  return sums;
}

// --- Templates ---------------------------------------------------------------

/**
 * Replaces every `{{name}}` in a template. Fails on a name it was not given, so a template can
 * never be published with a placeholder still in it.
 */
export function fillTemplate(text, values, where = "the template") {
  const missing = new Set();
  const filled = text.replace(/\{\{\s*([A-Za-z0-9_]+)\s*\}\}/g, (whole, key) => {
    if (values[key] === undefined || values[key] === null) {
      missing.add(key);
      return whole;
    }
    return String(values[key]);
  });
  if (missing.size > 0) throw new Error(`${where} needs ${[...missing].join(", ")}, which ${missing.size === 1 ? "was" : "were"} not given.`);
  return filled;
}

/**
 * Checks the address the release files will be downloaded from: https, no characters that
 * would end a quoted string in YAML, Ruby or shell, no trailing slash. Returns it cleaned.
 */
export function checkBaseUrl(url) {
  const trimmed = String(url ?? "").trim().replace(/\/+$/, "");
  if (!/^https:\/\/[^\s"'`<>\\$]+$/.test(trimmed)) {
    throw new Error(`"${url}" is not a plain https address. Give the folder the release files are downloaded from, such as https://github.com/<owner>/<repository>/releases/download/v1.2.3`);
  }
  return trimmed;
}

// --- Software bill of materials ----------------------------------------------

/** A name-based UUID (RFC 9562 version 5), so the same release always gets the same SBOM serial number. */
export function uuidV5(name, namespace = "6ba7b811-9dad-11d1-80b4-00c04fd430c8") {
  const space = Buffer.from(namespace.replace(/-/g, ""), "hex");
  const hash = createHash("sha1").update(Buffer.concat([space, Buffer.from(name, "utf8")])).digest();
  hash[6] = (hash[6] & 0x0f) | 0x50;
  hash[8] = (hash[8] & 0x3f) | 0x80;
  const hex = hash.subarray(0, 16).toString("hex");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** A package URL (purl) for a crate or an npm package. Scoped npm names keep their scope, with `@` encoded. */
export function purl(ecosystem, name, version) {
  const encoded = ecosystem === "npm" ? name.replace(/^@/, "%40") : name;
  return `pkg:${ecosystem}/${encoded}@${version}`;
}

/**
 * A license as CycloneDX wants it: an SPDX expression where the text is one, a name otherwise.
 * Old crates write `MIT/Apache-2.0`, which means `MIT OR Apache-2.0`.
 */
export function licenseEntry(text) {
  if (!text || !String(text).trim()) return [];
  const value = String(text).trim();
  const expression = value.replace(/\s*\/\s*/g, " OR ");
  const looksSpdx = /^[A-Za-z0-9.+\-() ]+$/.test(expression) && !/\b(SEE|IN|FILE|CUSTOM)\b/.test(expression);
  return looksSpdx ? [{ expression }] : [{ license: { name: value } }];
}

/** An npm integrity value (`sha512-<base64>`) as a CycloneDX hash. */
export function integrityHash(integrity) {
  const match = /^sha512-([A-Za-z0-9+/=]+)$/.exec(integrity ?? "");
  return match ? { alg: "SHA-512", content: Buffer.from(match[1], "base64").toString("hex") } : null;
}

/** The SHA-512 integrity of every package in a pnpm lockfile (version 9), by `name@version`. */
export function pnpmIntegrities(lockText) {
  const found = new Map();
  const entry = /^ {2}'?((?:@[^@\s'/]+\/)?[^@\s'/]+)@([^'\s:(]+)'?:\r?\n {4}resolution: \{integrity: (sha512-[A-Za-z0-9+/=]+)/gm;
  for (const match of lockText.matchAll(entry)) found.set(`${match[1]}@${match[2]}`, match[3]);
  return found;
}

/** The SHA-256 checksum of every crate from a registry in Cargo.lock, by `name@version`. */
export function cargoChecksums(lockText) {
  const found = new Map();
  for (const block of lockText.split(/\r?\n\[\[package\]\]\r?\n/)) {
    const name = /^name = "([^"]+)"/m.exec(block)?.[1];
    const version = /^version = "([^"]+)"/m.exec(block)?.[1];
    const checksum = /^checksum = "([0-9a-f]{64})"/m.exec(block)?.[1];
    if (name && version && checksum) found.set(`${name}@${version}`, checksum);
  }
  return found;
}

/**
 * A CycloneDX 1.6 bill of materials for the app.
 *
 * `app`: { name, version, license, repository, supplier, commit }.
 * `components`: { ecosystem, name, version, license, homepage, sha256, integrity, targets, dependsOn }
 * where `dependsOn` lists `ecosystem/name@version` keys of other components.
 * `direct`: the keys the app itself depends on. `timestamp`: ISO time, kept fixed per commit.
 */
export function cycloneDx({ app, components, direct, timestamp }) {
  const keyOf = (component) => `${component.ecosystem}/${component.name}@${component.version}`;
  const refOf = new Map(components.map((component) => [keyOf(component), purl(component.ecosystem, component.name, component.version)]));
  const appRef = `${app.name}@${app.version}`;
  const sorted = [...components].sort((a, b) => {
    const left = keyOf(a);
    const right = keyOf(b);
    return left < right ? -1 : left > right ? 1 : 0;
  });

  const entries = sorted.map((component) => {
    const hashes = [];
    if (component.sha256) hashes.push({ alg: "SHA-256", content: component.sha256 });
    const integrity = integrityHash(component.integrity);
    if (integrity) hashes.push(integrity);
    const properties = [{ name: "cct:ecosystem", value: component.ecosystem === "cargo" ? "Rust crate" : "npm package" }];
    if (component.targets?.length) properties.push({ name: "cct:targets", value: [...component.targets].sort().join(" ") });
    return {
      type: "library",
      "bom-ref": refOf.get(keyOf(component)),
      name: component.name,
      version: component.version,
      purl: refOf.get(keyOf(component)),
      ...(licenseEntry(component.license).length ? { licenses: licenseEntry(component.license) } : {}),
      ...(hashes.length ? { hashes } : {}),
      ...(component.homepage ? { externalReferences: [{ type: "website", url: component.homepage }] } : {}),
      properties,
    };
  });

  const dependencies = [{ ref: appRef, dependsOn: [...new Set(direct.map((key) => refOf.get(key)).filter(Boolean))].sort() }];
  for (const component of sorted) {
    const dependsOn = [...new Set((component.dependsOn ?? []).map((key) => refOf.get(key)).filter(Boolean))].sort();
    dependencies.push({ ref: refOf.get(keyOf(component)), dependsOn });
  }

  return {
    bomFormat: "CycloneDX",
    specVersion: "1.6",
    serialNumber: `urn:uuid:${uuidV5(`${app.repository}#${app.version}#${app.commit ?? ""}`)}`,
    version: 1,
    metadata: {
      timestamp,
      tools: { components: [{ type: "application", name: "release-artifacts.mjs", description: "scripts/release-artifacts.mjs in the ClaudeCodeToys repository" }] },
      component: {
        type: "application",
        "bom-ref": appRef,
        name: app.name,
        version: app.version,
        licenses: licenseEntry(app.license),
        supplier: { name: app.supplier },
        externalReferences: [{ type: "vcs", url: app.repository }],
        ...(app.commit ? { properties: [{ name: "cct:commit", value: app.commit }] } : {}),
      },
    },
    components: entries,
    dependencies,
  };
}

// --- Programs ----------------------------------------------------------------

/** The architecture a Windows program was built for, from its header: `x64`, `arm64` or null. */
export function peArchitecture(bytes) {
  if (bytes.length < 0x40 || bytes.toString("latin1", 0, 2) !== "MZ") return null;
  const at = bytes.readUInt32LE(0x3c);
  if (at + 6 > bytes.length || bytes.toString("latin1", at, at + 4) !== "PE\0\0") return null;
  return { 0x8664: "x64", 0xaa64: "arm64" }[bytes.readUInt16LE(at + 4)] ?? null;
}

const BUNDLE_TYPE = "__TAURI_BUNDLE_TYPE_VAR_";

/**
 * A copy of a program that says it was packed by the NSIS installer, as Tauri marks the one it
 * packs itself. The ARM64 program is packed by the installer hooks, so it is marked here.
 */
export function stampNsisBundleType(bytes) {
  const at = bytes.indexOf(`${BUNDLE_TYPE}UNK`, 0, "latin1");
  if (at < 0) {
    if (bytes.indexOf(`${BUNDLE_TYPE}NSS`, 0, "latin1") >= 0) return Buffer.from(bytes);
    throw new Error("the program has no bundle type to mark; was it built by tauri build?");
  }
  const marked = Buffer.from(bytes);
  marked.write("NSS", at + BUNDLE_TYPE.length, "latin1");
  return marked;
}
