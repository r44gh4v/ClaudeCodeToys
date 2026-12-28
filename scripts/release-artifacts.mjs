#!/usr/bin/env node
// Gathers everything a release page carries into release/<version>/ (ignored by git):
//
//   the installers `pnpm build` made, renamed to name product, version, platform and architecture
//   THIRD_PARTY_NOTICES.txt   license texts of everything that ships, for every platform built
//   ClaudeCodeToys_<version>.cdx.json   the same as a CycloneDX software bill of materials
//   RELEASE_NOTES.md          from CHANGELOG.md, with the downloads and how to check them; the
//                             text of the release rather than one of its files
//   SHA256SUMS                checksums of every file above except the notes
//
// It publishes, signs and uploads nothing. Run it after `pnpm build`:
//
//   pnpm release:artifacts
//   pnpm release:artifacts -- --from <folder> [--from <folder>...]   bundles built on other machines
//
// Options:
//   --from <folder>   where to look for bundles (repeatable). Default: the bundle folders under
//                     the cargo target folder (CARGO_TARGET_DIR, or target/).
//   --out <folder>    default release/<version>. It must be new, empty or an earlier release
//                     folder (one with SHA256SUMS); only the files of the earlier release are
//                     replaced, and a folder that overlaps the repository or a bundle folder is refused.
//   --tag <tag>       the tag being released (also read from RELEASE_TAG); must match the version
//   --strict          require a CHANGELOG.md section for this version, not only "Unreleased",
//                     and a README.md and SECURITY.md that no longer say nothing is released
//   --signed          leave out the paragraph that says the builds are not signed
//   --expect-repository <url>   fail unless Cargo.toml's repository is this address (the release
//                     workflow passes the repository it runs in, so the app's links are right)
//   --check           only check the above and print the version; gather nothing
//
// It refuses when Cargo.toml, package.json and tauri.conf.json disagree on the version.
// The maintainer's checklist: docs/distribution/releasing.md

import { execFileSync, execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, isAbsolute, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import {
  PRODUCT,
  UNRELEASED_TEXTS,
  VERSION_FILES,
  aurRecipe,
  cargoChecksums,
  changelogSection,
  cycloneDx,
  describeBundle,
  formatSha256sums,
  parseSha256sums,
  pnpmIntegrities,
  tomlString,
  unreleasedProblems,
  versionProblems,
  versionsFrom,
} from "./lib/release.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const options = (name) => args.flatMap((arg, at) => (arg === name && at + 1 < args.length ? [args[at + 1]] : []));
const fail = (message) => {
  console.error(`release-artifacts: ${message}`);
  process.exit(1);
};
const run = (command, commandArgs) => {
  const runOptions = { cwd: root, encoding: "utf8", maxBuffer: 512 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] };
  // On Windows pnpm is a .cmd script, which only a shell can start. The arguments used here are
  // fixed words, so they are written into the command line rather than passed one by one.
  if (process.platform === "win32" && command === "pnpm") {
    if (!commandArgs.every((arg) => /^[\w@./-]+$/.test(arg))) throw new Error(`refusing to pass ${commandArgs.join(" ")} through a shell`);
    return execSync([command, ...commandArgs].join(" "), runOptions);
  }
  return execFileSync(command, commandArgs, runOptions);
};
const git = (gitArgs) => {
  try {
    return execFileSync("git", gitArgs, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return "";
  }
};

// --- Is this a releasable state? ----------------------------------------------

const texts = Object.fromEntries(VERSION_FILES.map((file) => [file, readFileSync(join(root, file), "utf8")]));
const found = versionsFrom(texts);
const tag = option("--tag") ?? process.env.RELEASE_TAG ?? undefined;
const problems = versionProblems(found, tag);

const repository = tomlString(texts["Cargo.toml"], "workspace.package", "repository");
const tauri = JSON.parse(texts["apps/desktop/src-tauri/tauri.conf.json"]);
if (!repository || !/^https:\/\/\S+$/.test(repository)) problems.push("Cargo.toml has no https `repository` under [workspace.package]; the app's releases link is built from it.");
else if (tauri.bundle?.homepage !== repository) problems.push(`tauri.conf.json says bundle.homepage "${tauri.bundle?.homepage}", Cargo.toml says repository "${repository}". Make them the same address.`);
if (tauri.productName !== PRODUCT) problems.push(`tauri.conf.json names the product "${tauri.productName}"; these scripts and the package templates expect "${PRODUCT}".`);
const expectedRepository = option("--expect-repository");
if (expectedRepository && repository && expectedRepository.replace(/\/+$/, "").toLowerCase() !== repository.toLowerCase()) {
  problems.push(`Cargo.toml's repository is ${repository}, but this release is being made in ${expectedRepository}. The app links to the releases page of the first; change it in Cargo.toml and tauri.conf.json.`);
}

const version = found["Cargo.toml"];
const changelog = problems.length === 0 ? changelogSection(readFileSync(join(root, "CHANGELOG.md"), "utf8"), version) : null;
if (problems.length === 0 && !changelog) problems.push(`CHANGELOG.md has no section for ${version} and no "Unreleased" section to take the notes from.`);
if (problems.length === 0 && changelog.unreleased && flag("--strict")) {
  problems.push(`CHANGELOG.md has no section for ${version}. Rename "Unreleased" to "[${version}] - <date>" before releasing.`);
}
if (flag("--strict")) {
  problems.push(...unreleasedProblems(Object.fromEntries(Object.keys(UNRELEASED_TEXTS).map((file) => [file, readFileSync(join(root, file), "utf8")]))));
}
if (problems.length > 0) fail(`not releasing.\n  - ${problems.join("\n  - ")}`);
if (changelog.unreleased) console.warn(`note: CHANGELOG.md has no section for ${version} yet; the notes come from "Unreleased".`);
if (flag("--check")) {
  if (process.env.GITHUB_OUTPUT) writeFileSync(process.env.GITHUB_OUTPUT, `version=${version}\n`, { flag: "a" });
  console.log(`ready     ${PRODUCT} ${version}${tag ? ` (tag ${tag})` : ""}: one version everywhere, notes from "${changelog.title}"`);
  process.exit(0);
}

const commit = git(["rev-parse", "HEAD"]);
if (git(["status", "--porcelain", "--untracked-files=no"])) console.warn("note: the working tree has uncommitted changes; the artifacts may not match any commit.");

// --- Find the bundles -----------------------------------------------------------

const targetDir = resolve(process.env.CARGO_TARGET_DIR || join(root, "target"));
function defaultBundleFolders() {
  const folders = [join(targetDir, "release", "bundle")];
  // Builds for another target (`tauri build --target <triple>`) land in target/<triple>/release.
  if (existsSync(targetDir)) {
    for (const name of readdirSync(targetDir)) folders.push(join(targetDir, name, "release", "bundle"));
  }
  return folders.filter((folder) => existsSync(folder));
}
const fromFolders = options("--from").map((folder) => resolve(folder));
for (const folder of fromFolders) if (!existsSync(folder)) fail(`${folder} does not exist.`);
const searched = fromFolders.length > 0 ? fromFolders : defaultBundleFolders();

function* files(folder) {
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    const path = join(folder, entry.name);
    // A macOS .app is a folder; the disk image beside it is what gets published.
    if (entry.isDirectory() && !entry.name.endsWith(".app")) yield* files(path);
    else if (entry.isFile()) yield path;
  }
}

const artifacts = new Map();
for (const folder of searched) {
  for (const path of files(folder)) {
    const bundle = describeBundle(basename(path), version);
    if (!bundle) continue;
    const earlier = artifacts.get(bundle.name);
    if (earlier && earlier.source !== path) fail(`two files would both be published as ${bundle.name}:\n  ${earlier.source}\n  ${path}\nRemove the stale one or name the right folder with --from.`);
    artifacts.set(bundle.name, { ...bundle, source: path });
  }
}
if (artifacts.size === 0) {
  fail(`no installers for ${version} in ${searched.length > 0 ? searched.join(", ") : `${targetDir} (no bundle folders)`}. Build them first: pnpm build`);
}

// --- Write the release folder -------------------------------------------------

const out = resolve(option("--out") ?? join(root, "release", version));
// Whether `inner` is `outer` or lies inside it.
const within = (inner, outer) => {
  const path = relative(outer, inner);
  return path === "" || (!path.startsWith("..") && !isAbsolute(path));
};
if (within(root, out)) fail(`refusing to gather into ${out}: it holds the repository.`);
for (const folder of searched) {
  if (within(out, folder) || within(folder, out)) fail(`refusing to gather into ${out}: it overlaps ${folder}, where the bundles are read from. Name another folder with --out.`);
}
// An earlier gather is replaced file by file: the files its SHA256SUMS lists, the notes and the
// filled packages. Anything else in the folder is left alone, and a folder that holds files but
// no SHA256SUMS is not a release folder, so it is refused rather than emptied.
if (existsSync(out)) {
  const sumsFile = join(out, "SHA256SUMS");
  if (existsSync(sumsFile)) {
    let earlier;
    try {
      earlier = [...parseSha256sums(readFileSync(sumsFile, "utf8")).keys()];
    } catch (error) {
      fail(`${sumsFile} cannot be read (${error.message}); remove the folder by hand if it is an old release.`);
    }
    for (const name of [...earlier, "SHA256SUMS", "RELEASE_NOTES.md"]) {
      if (basename(name) !== name) fail(`${sumsFile} names ${name}, which is not a file in that folder.`);
      rmSync(join(out, name), { force: true });
    }
    rmSync(join(out, "packages"), { recursive: true, force: true });
  } else if (readdirSync(out).length > 0) {
    fail(`refusing to gather into ${out}: it holds files but is not an earlier release folder (it has no SHA256SUMS). Name an empty or new folder with --out.`);
  }
}
mkdirSync(out, { recursive: true });

const ordered = [...artifacts.values()].sort((a, b) => (a.name < b.name ? -1 : 1));
for (const artifact of ordered) copyFileSync(artifact.source, join(out, artifact.name));

const targets = [...new Set(ordered.flatMap((artifact) => artifact.targets))].sort();
if (targets.length === 0) fail("none of the bundles is for a platform these scripts know.");

// Notices, for every platform in this release at once.
execFileSync(process.execPath, [join(root, "scripts", "generate-notices.mjs"), ...targets.flatMap((target) => ["--target", target]), "--out", join(out, "THIRD_PARTY_NOTICES.txt")], {
  cwd: root,
  stdio: ["ignore", "inherit", "inherit"],
});

// --- Software bill of materials -------------------------------------------------

const components = new Map();
const direct = new Set();
const component = (key, fields) => {
  if (!components.has(key)) components.set(key, { ...fields, targets: new Set(), dependsOn: new Set() });
  return components.get(key);
};

// Rust: what is linked into the app on each platform, the same walk as the notices.
const crateSums = cargoChecksums(readFileSync(join(root, "Cargo.lock"), "utf8"));
for (const target of targets) {
  const metadata = JSON.parse(run("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", target]));
  const packages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const workspace = new Set(metadata.workspace_members);
  const app = metadata.packages.find((pkg) => pkg.name === "cct-desktop");
  if (!app) fail("cct-desktop is not in the workspace");
  const keyOf = (id) => `cargo/${packages.get(id).name}@${packages.get(id).version}`;
  const seen = new Set();
  const queue = [app.id];
  while (queue.length > 0) {
    const id = queue.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    const normal = (nodes.get(id)?.deps ?? []).filter((dep) => dep.dep_kinds.some((kind) => kind.kind === null)).map((dep) => dep.pkg);
    queue.push(...normal);
    const outside = normal.filter((dep) => !workspace.has(dep));
    if (workspace.has(id)) {
      for (const dep of outside) direct.add(keyOf(dep));
      continue;
    }
    const pkg = packages.get(id);
    const entry = component(keyOf(id), {
      ecosystem: "cargo",
      name: pkg.name,
      version: pkg.version,
      license: pkg.license ?? undefined,
      homepage: pkg.repository ?? pkg.homepage ?? `https://crates.io/crates/${pkg.name}`,
      sha256: crateSums.get(`${pkg.name}@${pkg.version}`),
    });
    entry.targets.add(target);
    for (const dep of outside) entry.dependsOn.add(keyOf(dep));
  }
}

// npm: what the interface bundle is built from.
const integrities = pnpmIntegrities(readFileSync(join(root, "pnpm-lock.yaml"), "utf8"));
const tree = JSON.parse(run("pnpm", ["--filter", "@cct/desktop", "list", "--prod", "--json", "--depth", "Infinity"]));
// pnpm also reads a package's license file when its manifest names none, as the notices do.
const detectedLicense = new Map();
for (const [license, entries] of Object.entries(JSON.parse(run("pnpm", ["--filter", "@cct/desktop", "licenses", "list", "--prod", "--json"])))) {
  for (const entry of entries) for (const version of entry.versions ?? []) detectedLicense.set(`${entry.name}@${version}`, license);
}
function walkNpm(dependencies, parent) {
  for (const [name, node] of Object.entries(dependencies ?? {})) {
    if (!node.version || node.version.startsWith("link:")) continue;
    const key = `npm/${name}@${node.version}`;
    if (parent) parent.dependsOn.add(key);
    else direct.add(key);
    const known = components.has(key);
    let manifest = {};
    if (!known && node.path && existsSync(join(node.path, "package.json"))) manifest = JSON.parse(readFileSync(join(node.path, "package.json"), "utf8"));
    const repositoryUrl = typeof manifest.repository === "string" ? manifest.repository : manifest.repository?.url;
    const entry = component(key, {
      ecosystem: "npm",
      name,
      version: node.version,
      license: (typeof manifest.license === "string" ? manifest.license : manifest.license?.type) ?? detectedLicense.get(`${name}@${node.version}`),
      homepage: manifest.homepage ?? repositoryUrl?.replace(/^git\+/, "").replace(/\.git$/, "") ?? `https://www.npmjs.com/package/${name}`,
      integrity: integrities.get(`${name}@${node.version}`),
    });
    if (!known) walkNpm(node.dependencies, entry);
  }
}
for (const project of tree) walkNpm(project.dependencies, null);

const timestamp = (() => {
  const committed = git(["log", "-1", "--format=%cI"]);
  if (committed) return new Date(committed).toISOString().replace(/\.\d{3}Z$/, "Z");
  if (process.env.SOURCE_DATE_EPOCH) return new Date(Number(process.env.SOURCE_DATE_EPOCH) * 1000).toISOString().replace(/\.\d{3}Z$/, "Z");
  return new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
})();
const sbom = cycloneDx({
  app: { name: PRODUCT, version, license: tauri.bundle?.license ?? "Apache-2.0", repository, supplier: tauri.bundle?.publisher ?? "r44gh4v", commit: commit || undefined },
  components: [...components.values()].map((entry) => ({ ...entry, targets: [...entry.targets], dependsOn: [...entry.dependsOn] })),
  direct: [...direct],
  timestamp,
});
const sbomName = `${PRODUCT}_${version}.cdx.json`;
writeFileSync(join(out, sbomName), `${JSON.stringify(sbom, null, 2)}\n`);

// --- The Arch recipe --------------------------------------------------------------

const sha256 = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");

// Attached to the release, so that Arch users can build the package from the .deb; its
// addresses are where this release's files will be once it is published.
const debs = Object.fromEntries(
  ordered
    .filter((artifact) => artifact.kind === "Debian and Ubuntu package")
    .map((artifact) => [artifact.arch, { url: `${repository}/releases/download/v${version}/${artifact.name}`, sha256: sha256(join(out, artifact.name)) }]),
);
const extras = [];
if (debs.amd64) {
  writeFileSync(join(out, "PKGBUILD"), aurRecipe(readFileSync(join(root, "packaging", "aur", "PKGBUILD"), "utf8"), { version, repository, debs }, "packaging/aur/PKGBUILD"));
  extras.push("PKGBUILD");
}

// --- Release notes ---------------------------------------------------------------

const describe = (artifact) => {
  const where = {
    "windows null": "Windows on x64 and ARM PCs",
    "macos universal": "Macs with Apple silicon or an Intel processor",
    "linux amd64": "Linux on x86-64",
    "linux x86_64": "Linux on x86-64",
    "linux arm64": "Linux on ARM64",
    "linux aarch64": "Linux on ARM64",
  }[`${artifact.platform} ${artifact.arch}`];
  const how = {
    "Windows installer": "installs for your user account only; no administrator rights needed",
    "macOS disk image": "open it and drag the app to Applications",
    "Debian and Ubuntu package": "`sudo apt install ./<file>`",
    "RPM package": "`sudo dnf install ./<file>`",
  }[artifact.kind];
  return `| \`${artifact.name}\` | ${where}: ${how} |`;
};
const notes = [
  `# ${PRODUCT} ${version}`,
  "",
  `> **Independent project.** ${PRODUCT} is not made, endorsed or supported by Anthropic. "Claude" and "Claude Code" are trademarks of Anthropic, PBC, used here only to say what this tool works with.`,
  "",
  changelog.body,
  "",
  "## Downloads",
  "",
  "| File | For |",
  "|---|---|",
  ...ordered.map(describe),
  ...(extras.length ? ["| `PKGBUILD` | Arch Linux: put it in an empty folder and run `makepkg -Csi` |"] : []),
  "",
  `\`SHA256SUMS\` lists the SHA-256 checksum of every file here. To check a download, compare its checksum with the list: \`Get-FileHash <file>\` in PowerShell, \`shasum -a 256 <file>\` on macOS, or \`sha256sum --ignore-missing -c SHA256SUMS\` on Linux.`,
  "",
  `The checksums come from this page too. To check that a file was built by this project's release workflow, use the GitHub command line tool: \`gh attestation verify <file> --repo ${new URL(repository).pathname.slice(1)}\`.`,
  "",
  `\`THIRD_PARTY_NOTICES.txt\` lists the open-source software inside the app with its licenses. \`${sbomName}\` is the same list as a CycloneDX software bill of materials.`,
  ...(flag("--signed")
    ? []
    : [
        "",
        "## These builds are not signed",
        "",
        "Windows may warn that the installer comes from an unknown publisher; check the file against `SHA256SUMS` before you choose to run it anyway. macOS refuses to open an app that Apple has not notarised until you allow it under System Settings, Privacy & Security.",
      ]),
  "",
];
writeFileSync(join(out, "RELEASE_NOTES.md"), notes.join("\n"));

// --- Checksums, last, over every file the release page offers --------------------

// The notes become the release's text rather than one of its files.
// Only the files written above: anything else already in the folder is not part of the release.
const published = [...ordered.map((artifact) => artifact.name), ...extras, "THIRD_PARTY_NOTICES.txt", sbomName];
writeFileSync(join(out, "SHA256SUMS"), formatSha256sums(published.map((name) => ({ name, sha256: sha256(join(out, name)) }))));

console.log(`release   ${PRODUCT} ${version}${tag ? ` (tag ${tag})` : ""}${commit ? ` at ${commit.slice(0, 12)}` : ""}`);
console.log(`folder    ${out}`);
for (const artifact of ordered) console.log(`artifact  ${artifact.name}  (${(statSync(join(out, artifact.name)).size / 1024 / 1024).toFixed(1)} MB, from ${relative(root, artifact.source) || artifact.source})`);
console.log(`notices   THIRD_PARTY_NOTICES.txt for ${targets.join(", ")}`);
console.log(`sbom      ${sbomName}: ${sbom.components.length} components`);
console.log(`notes     RELEASE_NOTES.md from the "${changelog.title}" section of CHANGELOG.md`);
console.log(`sums      SHA256SUMS: ${published.length} files`);
console.log("Nothing was published. The package-manager manifests are made after publishing, from the published SHA256SUMS: docs/distribution/releasing.md");
