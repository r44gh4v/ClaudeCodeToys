#!/usr/bin/env node
// Fills the package-manager templates in packaging/ for one release, from the release's
// SHA256SUMS and the address its files will be downloaded from. It reads local files only and
// contacts nothing; submitting the results is the maintainer's step (docs/distribution/releasing.md).
//
// The checksums must be those of the files at --base-url. A local `pnpm build` is not
// byte-identical to the release workflow's, so after publishing, download the published
// SHA256SUMS (and, to have them checked too, the installers) into a folder and name it:
//
//   pnpm release:manifests -- --release <folder with the published SHA256SUMS> --base-url https://github.com/r44gh4v/ClaudeCodeToys/releases/download/v1.0.0
//
// Options:
//   --base-url <url>    the folder the release files are downloaded from (required)
//   --release <folder>  the folder holding that release's SHA256SUMS (required; there is no
//                       default, so a local gather cannot be paired with the published address
//                       by mistake). Files that are also in the folder are checked against it.
//
// Writes into <release>/packages/:
//   winget/manifests/r/r44gh4v/ClaudeCodeToys/<version>/  three files in the winget-pkgs layout (not submitted; see releasing.md)
//   aur/PKGBUILD and aur/.SRCINFO                         for the AUR package claudecodetoys-bin
// The Homebrew tap writes its own cask from the published release.
// A package manager whose file is not in the release is skipped, and the reason printed.

import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { VERSION_FILES, artifactName, aurRecipe, checkBaseUrl, fillTemplate, parseSha256sums, tomlString, versionProblems, versionsFrom } from "./lib/release.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const fail = (message) => {
  console.error(`fill-package-manifests: ${message}`);
  process.exit(1);
};

const texts = Object.fromEntries(VERSION_FILES.map((file) => [file, readFileSync(join(root, file), "utf8")]));
const found = versionsFrom(texts);
const problems = versionProblems(found);
if (problems.length > 0) fail(`the versions are not ready for a release:\n  - ${problems.join("\n  - ")}`);
const version = found["Cargo.toml"];
const repository = tomlString(texts["Cargo.toml"], "workspace.package", "repository");
if (!repository) fail("Cargo.toml has no repository under [workspace.package].");

let baseUrl;
try {
  baseUrl = checkBaseUrl(option("--base-url"));
} catch (error) {
  fail(error.message);
}

if (!option("--release")) {
  fail("name the folder that holds the SHA256SUMS of the files at --base-url: --release <folder>. For a published release that is the SHA256SUMS downloaded from the release page; a local build's checksums differ from the workflow's.");
}
const release = resolve(option("--release"));
const sumsFile = join(release, "SHA256SUMS");
if (!existsSync(sumsFile)) fail(`${sumsFile} does not exist. Put the release's SHA256SUMS there (downloaded from the release page, or from pnpm release:artifacts for a local trial).`);
const sums = parseSha256sums(readFileSync(sumsFile, "utf8"));

/** The checksum of a published file, checked against the file itself when it is here. */
function checksumOf(name) {
  const sum = sums.get(name);
  if (!sum) return null;
  const local = join(release, name);
  if (existsSync(local)) {
    const actual = createHash("sha256").update(readFileSync(local)).digest("hex");
    if (actual !== sum) fail(`${name} in ${release} does not match its line in SHA256SUMS; the file and the checksums come from different builds.`);
  }
  return sum;
}

const packages = join(release, "packages");
rmSync(packages, { recursive: true, force: true });

/** Fills one template into the output folder. Lines starting with ## are notes for maintainers. */
function write(template, target, values) {
  const text = readFileSync(join(root, "packaging", template), "utf8")
    .split(/\r?\n/)
    .filter((line) => !line.startsWith("##"))
    .join("\n");
  const filled = fillTemplate(text, values, `packaging/${template}`);
  mkdirSync(dirname(join(packages, target)), { recursive: true });
  writeFileSync(join(packages, target), filled);
  return target;
}

const common = { version, repository, baseUrl };
const results = [];
const skip = (manager, files) => results.push(`skipped   ${manager}: the release has no ${files.join(" or ")}`);

// winget: the Windows installer, run with /CHANNEL=winget.
{
  const installer = artifactName(version, "windows", null, "-setup.exe");
  const sum = checksumOf(installer);
  if (!sum) skip("winget", [installer]);
  else {
    const folder = `winget/manifests/r/r44gh4v/ClaudeCodeToys/${version}`;
    // winget-pkgs writes checksums in capitals.
    const values = { ...common, windowsX64Url: `${baseUrl}/${installer}`, windowsX64Sha256: sum.toUpperCase() };
    for (const name of ["r44gh4v.ClaudeCodeToys.yaml", "r44gh4v.ClaudeCodeToys.installer.yaml", "r44gh4v.ClaudeCodeToys.locale.en-US.yaml"]) {
      results.push(`wrote     ${write(`winget/${name}`, `${folder}/${name}`, values)}`);
    }
  }
}

// AUR: the .deb packages, repackaged. The release already carries a filled PKGBUILD; this
// adds the .SRCINFO the AUR wants beside it.
{
  const debs = {};
  for (const arch of ["amd64", "arm64"]) {
    const deb = artifactName(version, "linux", arch, ".deb");
    const sum = checksumOf(deb);
    if (sum) debs[arch] = { url: `${baseUrl}/${deb}`, sha256: sum };
  }
  if (!debs.amd64) skip("AUR", [artifactName(version, "linux", "amd64", ".deb")]);
  else {
    for (const name of ["PKGBUILD", ".SRCINFO"]) {
      const text = aurRecipe(readFileSync(join(root, "packaging", "aur", name), "utf8"), { version, repository, debs }, `packaging/aur/${name}`);
      mkdirSync(join(packages, "aur"), { recursive: true });
      writeFileSync(join(packages, "aur", name), text);
      results.push(`wrote     aur/${name}`);
    }
  }
}

console.log(`manifests ${version}, files from ${baseUrl}`);
for (const line of results) console.log(line);
if (!results.some((line) => line.startsWith("wrote"))) fail("nothing to fill: the release holds none of the files the package managers point at.");
console.log(`folder    ${packages}`);
console.log("Nothing was submitted. Each manager's steps are in docs/distribution/releasing.md.");
