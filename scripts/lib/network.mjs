// The shipped app has no HTTP client or TLS library. A dependency can be
// there for one system only, so every system an installer is built for is
// looked at, whichever one the check runs on.

/** The Rust targets of the installers. Not Android or iOS, which are not built. */
export const shippedTargets = [
  "x86_64-pc-windows-msvc",
  "aarch64-pc-windows-msvc",
  "x86_64-apple-darwin",
  "aarch64-apple-darwin",
  "x86_64-unknown-linux-gnu",
  "aarch64-unknown-linux-gnu",
];

/** What must not be linked: network libraries, and the development bridge. */
const forbidden = ["reqwest", "hyper", "ureq", "curl", "isahc", "attohttpc", "surf", "h2", "h3", "quinn", "tungstenite", "tokio-tungstenite", "native-tls", "rustls", "openssl", "cct-devbridge"];

/**
 * The forbidden crates the app links, each with the systems it links it on.
 * `listed` returns `cargo tree --prefix none` of the app for one target.
 */
export function networkProblems(listed) {
  const found = new Map();
  for (const target of shippedTargets) {
    const linked = new Set(listed(target).split(/\r?\n/).map((line) => line.split(" ")[0]));
    for (const name of forbidden) {
      if (linked.has(name)) found.set(name, [...(found.get(name) ?? []), target]);
    }
  }
  return [...found].map(([name, targets]) => ({ name, targets }));
}
