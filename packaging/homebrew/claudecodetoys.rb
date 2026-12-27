## Template. `pnpm release:manifests` fills the {{...}} values and drops these ## lines; the
## filled copy goes to Casks/claudecodetoys.rb in the project's own tap (r44gh4v/homebrew-tap).
## Keep the cask's name: the app recognises a Homebrew install by its Caskroom folder, which is
## named after the cask (CASK_NAME in crates/infrastructure/src/system.rs).
cask "claudecodetoys" do
  arch arm: "aarch64", intel: "x64"

  version "{{version}}"
  sha256 arm:   "{{macosAarch64Sha256}}",
         intel: "{{macosX64Sha256}}"

  url "{{baseUrl}}/ClaudeCodeToys_#{version}_macos_#{arch}.dmg"
  name "ClaudeCodeToys"
  desc "Independent desktop toolbox for Claude Code"
  homepage "{{repository}}"

  # Homebrew brings the updates; the app never replaces its own files.
  auto_updates false

  app "ClaudeCodeToys.app"

  zap trash: [
    "~/Library/Application Support/io.github.r44gh4v.claudecodetoys",
    "~/Library/Caches/io.github.r44gh4v.claudecodetoys",
    "~/Library/Logs/io.github.r44gh4v.claudecodetoys",
    "~/Library/Saved Application State/io.github.r44gh4v.claudecodetoys.savedState",
    "~/Library/WebKit/io.github.r44gh4v.claudecodetoys",
  ]

  caveats <<~EOS
    ClaudeCodeToys is not notarised by Apple yet. If macOS refuses to open it,
    allow it under System Settings, Privacy & Security.
  EOS
end
