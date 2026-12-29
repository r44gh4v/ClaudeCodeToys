// Tests for the release helpers. Run with `pnpm test:scripts` (Node's own test runner).

import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { linkTargets } from "./docs.mjs";
import {
  VERSION_FILES,
  artifactName,
  aurPkgver,
  aurRecipe,
  cargoChecksums,
  changelogSection,
  checkBaseUrl,
  cycloneDx,
  describeBundle,
  fillTemplate,
  formatSha256sums,
  integrityHash,
  licenseEntry,
  parseSha256sums,
  peArchitecture,
  pnpmIntegrities,
  purl,
  stampNsisBundleType,
  tomlString,
  uuidV5,
  UNRELEASED_TEXTS,
  unreleasedProblems,
  versionProblems,
  versionsFrom,
} from "./release.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");

test("reads a field from one table of Cargo.toml and no other", () => {
  const cargo = '[package]\nversion = "9.9.9"\n\n[workspace.package] # shared\nversion = "1.0.0"\nrepository = "https://example.org/x"\n';
  assert.equal(tomlString(cargo, "workspace.package", "version"), "1.0.0");
  assert.equal(tomlString(cargo, "package", "version"), "9.9.9");
  assert.equal(tomlString(cargo, "workspace.package", "homepage"), undefined);
});

test("the repository holds one version everywhere", () => {
  const texts = Object.fromEntries(VERSION_FILES.map((file) => [file, readFileSync(join(root, file), "utf8")]));
  const found = versionsFrom(texts);
  assert.deepEqual(versionProblems(found), []);
  assert.equal(new Set(Object.values(found)).size, 1);
});

test("refuses versions that differ, are missing, are not versions, or do not match the tag", () => {
  assert.match(versionProblems({ a: "1.0.0", b: "0.2.0" }).join(" "), /differ: a 1\.0\.0, b 0\.2\.0/);
  assert.match(versionProblems({ a: undefined, b: "1.0.0" }).join(" "), /a has no version/);
  assert.match(versionProblems({ a: "1.0" }).join(" "), /not a version/);
  assert.match(versionProblems({ a: "1.0.0" }, "v0.1.1").join(" "), /tag v0\.1\.1 does not match/);
  assert.deepEqual(versionProblems({ a: "1.0.0", b: "1.0.0" }, "v1.0.0"), []);
  assert.deepEqual(versionProblems({ a: "1.2.3-beta.1" }, "1.2.3-beta.1"), []);
});

test("a release is refused while the documents say there is none", () => {
  const today = Object.fromEntries(Object.keys(UNRELEASED_TEXTS).map((file) => [file, readFileSync(join(root, file), "utf8")]));
  // Before the first release every sentence is there, so none can be reworded unnoticed.
  const said = unreleasedProblems(today).length;
  assert.ok(said === 0 || said === Object.values(UNRELEASED_TEXTS).flat().length, `${said} of the sentences are there`);
  assert.deepEqual(unreleasedProblems({ "README.md": "Download it.", "SECURITY.md": "The latest version gets fixes." }), []);
  assert.match(unreleasedProblems({ "README.md": "x, not released.", "SECURITY.md": "" }).join(" "), /README\.md still says "not released"/);
});

test("release notes come from the version's section, or from Unreleased", () => {
  const changelog = [
    "# Changelog",
    "",
    "## Unreleased",
    "",
    "### Added",
    "- Something new.",
    "",
    "## [1.0.0] - 2026-12-01",
    "",
    "- First release.",
    "",
    "[Unreleased]: https://example.org/compare/v1.0.0...HEAD",
    "[1.0.0]: https://example.org/releases/tag/v1.0.0",
    "",
  ].join("\r\n");
  assert.deepEqual(changelogSection(changelog, "1.0.0"), { title: "[1.0.0] - 2026-12-01", unreleased: false, body: "- First release." });
  assert.deepEqual(changelogSection(changelog, "0.2.0"), { title: "Unreleased", unreleased: true, body: "### Added\n- Something new." });
  // 1.0.0 must not match a heading for 1.0.01 or 11.0.0.
  assert.equal(changelogSection("## 1.0.01\n\nx\n", "1.0.0"), null);
  assert.equal(changelogSection("# Changelog\n\nNothing yet.\n", "1.0.0"), null);
});

test("the project's own changelog has a section the notes can come from", () => {
  const texts = Object.fromEntries(VERSION_FILES.map((file) => [file, readFileSync(join(root, file), "utf8")]));
  const version = versionsFrom(texts)["Cargo.toml"];
  const notes = changelogSection(readFileSync(join(root, "CHANGELOG.md"), "utf8"), version);
  assert.ok(notes, `CHANGELOG.md has an "Unreleased" or a ${version} section`);
});

// The section is copied into the release notes as it stands, where an address
// relative to the repository leads nowhere.
test("every link in the changelog works on a release page", () => {
  const repository = /^repository = "([^"]+)"/m.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))[1];
  const links = linkTargets(readFileSync(join(root, "CHANGELOG.md"), "utf8"));
  assert.ok(links.length > 0);
  for (const link of links) {
    assert.match(link, /^https:\/\//, link);
    const file = link.startsWith(`${repository}/blob/main/`) ? link.slice(`${repository}/blob/main/`.length).split("#")[0] : null;
    if (file) assert.ok(existsSync(join(root, file)), `${link}: no such file`);
  }
});

test("names bundles by product, version, platform and architecture", () => {
  assert.deepEqual(describeBundle("ClaudeCodeToys_1.0.0_x64-setup.exe", "1.0.0"), {
    platform: "windows",
    arch: null,
    kind: "Windows installer",
    targets: ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"],
    name: "ClaudeCodeToys_1.0.0_windows-setup.exe",
  });
  const names = {
    "ClaudeCodeToys_1.0.0_universal.dmg": "ClaudeCodeToys_1.0.0_macos_universal.dmg",
    "ClaudeCodeToys_1.0.0_amd64.deb": "ClaudeCodeToys_1.0.0_linux_amd64.deb",
    "ClaudeCodeToys_1.0.0_arm64.deb": "ClaudeCodeToys_1.0.0_linux_arm64.deb",
    "ClaudeCodeToys-1.0.0-1.x86_64.rpm": "ClaudeCodeToys_1.0.0_linux_x86_64.rpm",
    "ClaudeCodeToys-1.0.0-1.aarch64.rpm": "ClaudeCodeToys_1.0.0_linux_aarch64.rpm",
  };
  for (const [built, published] of Object.entries(names)) assert.equal(describeBundle(built, "1.0.0")?.name, published, built);
  assert.deepEqual(describeBundle("ClaudeCodeToys_1.0.0_universal.dmg", "1.0.0")?.targets, ["x86_64-apple-darwin", "aarch64-apple-darwin"]);
  // Other versions, other products, other kinds of file and the updater's archives are left
  // alone, as are the single-architecture builds that are not published.
  for (const other of [
    "ClaudeCodeToys_0.0.9_x64-setup.exe",
    "Other_1.0.0_x64-setup.exe",
    "ClaudeCodeToys_1.0.0_arm64-setup.exe",
    "ClaudeCodeToys_1.0.0_x64.dmg",
    "ClaudeCodeToys_1.0.0_x64_en-US.msi",
    "ClaudeCodeToys_1.0.0_x64-setup.exe.sig",
    "ClaudeCodeToys_1.0.0_amd64.AppImage",
  ]) {
    assert.equal(describeBundle(other, "1.0.0"), null, other);
  }
  assert.equal(artifactName("1.0.0", "linux", "amd64", ".deb"), "ClaudeCodeToys_1.0.0_linux_amd64.deb");
});

test("fills the Arch recipe for the architectures the release has", () => {
  const template = readFileSync(join(root, "packaging", "aur", "PKGBUILD"), "utf8");
  const release = { version: "1.0.0", repository: "https://example.org/repo" };
  const amd64 = { url: "https://example.org/a.deb", sha256: "a".repeat(64) };
  const both = aurRecipe(template, { ...release, debs: { amd64, arm64: { url: "https://example.org/b.deb", sha256: "b".repeat(64) } } });
  assert.match(both, /arch=\('x86_64' 'aarch64'\)/);
  assert.match(both, /source_aarch64=\("https:\/\/example.org\/b.deb"\)/);
  const one = aurRecipe(template, { ...release, debs: { amd64 } });
  assert.match(one, /arch=\('x86_64'\)/);
  assert.doesNotMatch(one, /aarch64|\{\{|^##/m);
  const info = aurRecipe(readFileSync(join(root, "packaging", "aur", ".SRCINFO"), "utf8"), { ...release, debs: { amd64 } });
  assert.doesNotMatch(info, /aarch64|\{\{/);
});

test("writes and reads SHA256SUMS in the sha256sum format", () => {
  const a = "a".repeat(64);
  const b = "B".repeat(64);
  const text = formatSha256sums([
    { name: "z.deb", sha256: a },
    { name: "a.exe", sha256: b.toLowerCase() },
  ]);
  assert.equal(text, `${"b".repeat(64)}  a.exe\n${a}  z.deb\n`);
  assert.deepEqual([...parseSha256sums(`${b} *a.exe\r\n\r\n${a}  z.deb\n`)], [
    ["a.exe", "b".repeat(64)],
    ["z.deb", a],
  ]);
  assert.throws(() => parseSha256sums("not a checksum\n"), /not a checksum/);
});

test("fills every placeholder or refuses", () => {
  assert.equal(fillTemplate("v{{version}} at {{ url }}", { version: "1.0.0", url: "https://x" }), "v1.0.0 at https://x");
  assert.throws(() => fillTemplate("{{version}} {{sha}} {{url}}", { version: "1" }, "PKGBUILD"), /PKGBUILD needs sha, url, which were not given/);
  // Shell and Ruby interpolation is left alone.
  assert.equal(fillTemplate("${pkgver} #{version}", {}), "${pkgver} #{version}");
});

test("gives the AUR a pkgver without hyphens", () => {
  assert.equal(aurPkgver("1.0.0"), "1.0.0");
  assert.equal(aurPkgver("1.1.0-beta.1"), "1.1.0_beta.1");
  assert.equal(aurPkgver("2.0.0-rc-2"), "2.0.0_rc_2");
});

test("accepts only a plain https address for downloads", () => {
  assert.equal(checkBaseUrl(" https://example.org/download/v1.0.0/ "), "https://example.org/download/v1.0.0");
  for (const bad of ["http://example.org", "https://example.org/a b", 'https://example.org/"x', "https://example.org/$(id)", "", undefined]) {
    assert.throws(() => checkBaseUrl(bad), /not a plain https address/, String(bad));
  }
});

test("name-based UUIDs match the standard's example", () => {
  // RFC 9562 and Python's uuid5(NAMESPACE_DNS, "www.example.com").
  assert.equal(uuidV5("www.example.com", "6ba7b810-9dad-11d1-80b4-00c04fd430c8"), "2ed6657d-e927-568b-95e1-2665a8aea6a2");
});

test("describes packages the way CycloneDX expects", () => {
  assert.equal(purl("npm", "@tauri-apps/api", "2.12.4"), "pkg:npm/%40tauri-apps/api@2.12.4");
  assert.equal(purl("cargo", "serde", "1.0.0"), "pkg:cargo/serde@1.0.0");
  assert.deepEqual(licenseEntry("MIT/Apache-2.0"), [{ expression: "MIT OR Apache-2.0" }]);
  assert.deepEqual(licenseEntry("(MIT OR CC0-1.0)"), [{ expression: "(MIT OR CC0-1.0)" }]);
  assert.deepEqual(licenseEntry("SEE LICENSE IN LICENSE.md"), [{ license: { name: "SEE LICENSE IN LICENSE.md" } }]);
  assert.deepEqual(licenseEntry(undefined), []);
  assert.deepEqual(integrityHash("sha512-AAEC"), { alg: "SHA-512", content: "000102" });
  assert.equal(integrityHash("sha1-abc"), null);
});

test("reads checksums from the lockfiles", () => {
  const cargoLock = '[[package]]\nname = "a"\nversion = "1.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "' + "c".repeat(64) + '"\n\n[[package]]\nname = "cct-domain"\nversion = "1.0.0"\n';
  assert.deepEqual([...cargoChecksums(cargoLock)], [["a@1.0.0", "c".repeat(64)]]);
  const pnpmLock = "packages:\n\n  '@scope/pkg@1.2.3':\n    resolution: {integrity: sha512-AAEC}\n\n  plain@4.5.6:\n    resolution: {integrity: sha512-AQID}\n    engines: {node: '>=18'}\n";
  assert.deepEqual([...pnpmIntegrities(pnpmLock)], [
    ["@scope/pkg@1.2.3", "sha512-AAEC"],
    ["plain@4.5.6", "sha512-AQID"],
  ]);
  // The real lockfiles parse and hold what the app ships.
  assert.ok(cargoChecksums(readFileSync(join(root, "Cargo.lock"), "utf8")).size > 100);
  assert.ok(pnpmIntegrities(readFileSync(join(root, "pnpm-lock.yaml"), "utf8")).size > 100);
});

test("builds a bill of materials that names every component once, with its dependencies", () => {
  const sbom = cycloneDx({
    app: { name: "ClaudeCodeToys", version: "1.0.0", license: "Apache-2.0", repository: "https://example.org/repo", supplier: "r44gh4v", commit: "abc" },
    components: [
      { ecosystem: "npm", name: "@scope/ui", version: "1.0.0", license: "MIT", integrity: "sha512-AAEC", dependsOn: ["npm/helper@2.0.0"] },
      { ecosystem: "npm", name: "helper", version: "2.0.0", license: "ISC" },
      { ecosystem: "cargo", name: "serde", version: "1.0.0", license: "MIT OR Apache-2.0", sha256: "d".repeat(64), targets: ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"] },
    ],
    direct: ["npm/@scope/ui@1.0.0", "cargo/serde@1.0.0", "cargo/not-shipped@1.0.0"],
    timestamp: "2026-12-01T00:00:00Z",
  });
  assert.equal(sbom.bomFormat, "CycloneDX");
  assert.equal(sbom.specVersion, "1.6");
  assert.match(sbom.serialNumber, /^urn:uuid:[0-9a-f]{8}-[0-9a-f]{4}-5[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.equal(sbom.metadata.component.name, "ClaudeCodeToys");
  assert.deepEqual(
    sbom.components.map((component) => component.purl),
    ["pkg:cargo/serde@1.0.0", "pkg:npm/%40scope/ui@1.0.0", "pkg:npm/helper@2.0.0"],
  );
  const serde = sbom.components[0];
  assert.deepEqual(serde.hashes, [{ alg: "SHA-256", content: "d".repeat(64) }]);
  assert.deepEqual(serde.properties.at(-1), { name: "cct:targets", value: "aarch64-apple-darwin x86_64-pc-windows-msvc" });
  assert.deepEqual(sbom.dependencies[0], { ref: "ClaudeCodeToys@1.0.0", dependsOn: ["pkg:cargo/serde@1.0.0", "pkg:npm/%40scope/ui@1.0.0"] });
  assert.deepEqual(sbom.dependencies.find((entry) => entry.ref === "pkg:npm/%40scope/ui@1.0.0")?.dependsOn, ["pkg:npm/helper@2.0.0"]);
  // The same input gives the same document: a release can be rebuilt and compared.
  assert.equal(JSON.stringify(sbom), JSON.stringify(cycloneDx({ ...sbomInput() })));

  function sbomInput() {
    return {
      app: { name: "ClaudeCodeToys", version: "1.0.0", license: "Apache-2.0", repository: "https://example.org/repo", supplier: "r44gh4v", commit: "abc" },
      components: [
        { ecosystem: "cargo", name: "serde", version: "1.0.0", license: "MIT OR Apache-2.0", sha256: "d".repeat(64), targets: ["aarch64-apple-darwin", "x86_64-pc-windows-msvc"] },
        { ecosystem: "npm", name: "helper", version: "2.0.0", license: "ISC" },
        { ecosystem: "npm", name: "@scope/ui", version: "1.0.0", license: "MIT", integrity: "sha512-AAEC", dependsOn: ["npm/helper@2.0.0"] },
      ],
      direct: ["cargo/serde@1.0.0", "npm/@scope/ui@1.0.0"],
      timestamp: "2026-12-01T00:00:00Z",
    };
  }
});

test("reads a program's architecture and marks its bundle type", () => {
  const program = (machine) => {
    const bytes = Buffer.alloc(0x100);
    bytes.write("MZ");
    bytes.writeUInt32LE(0x80, 0x3c);
    bytes.write("PE\0\0", 0x80, "latin1");
    bytes.writeUInt16LE(machine, 0x84);
    return bytes;
  };
  assert.equal(peArchitecture(program(0x8664)), "x64");
  assert.equal(peArchitecture(program(0xaa64)), "arm64");
  assert.equal(peArchitecture(program(0x14c)), null);
  assert.equal(peArchitecture(Buffer.from("not a program")), null);

  const unmarked = Buffer.from("before__TAURI_BUNDLE_TYPE_VAR_UNKafter");
  const marked = stampNsisBundleType(unmarked);
  assert.equal(marked.toString(), "before__TAURI_BUNDLE_TYPE_VAR_NSSafter");
  assert.equal(unmarked.toString(), "before__TAURI_BUNDLE_TYPE_VAR_UNKafter");
  assert.equal(stampNsisBundleType(marked).toString(), marked.toString());
  assert.throws(() => stampNsisBundleType(Buffer.from("nothing here")), /no bundle type/);
});
