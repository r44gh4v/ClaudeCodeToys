#!/usr/bin/env node
// Tries the Windows installer inside Windows Sandbox and reports what happened: a silent install
// for the current user, the app starting and the install channel it reports, closing it, a second
// install over the first, a silent uninstall, and what is left afterwards. Nothing is installed on
// this computer: the sandbox is thrown away when it closes.
//
//   pnpm build
//   pnpm release:try [path-to-setup.exe] [--channel <name>] [--work <folder>] [--keep-open] [--leave-webview2]
//
// --channel passes /CHANNEL=<name> to the installer, as the winget manifest does, and expects the
// app to report that channel; without it the installer should record "direct".
// --work is where the sandbox's input and result go (default target/installer-sandbox); only its
// in/ and out/ folders and trial.wsb are replaced.
// --leave-webview2 keeps the sandbox's WebView2 registration as it is, even when it names a
// version whose files are missing (see the note in the script), to see how the app copes.
//
// Needs the "Windows Sandbox" feature. The sandbox has no network access and about 4 GB of memory.
// The Microsoft Store package has its own trial: scripts/try-msix-in-sandbox.mjs.

import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { PRODUCT, VERSION_FILES, versionsFrom } from "./lib/release.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fail = (message) => {
  console.error(`try-installer-in-sandbox: ${message}`);
  process.exit(1);
};
if (process.platform !== "win32") fail("Windows Sandbox only exists on Windows.");

const args = process.argv.slice(2);
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const keepOpen = args.includes("--keep-open");
const leaveWebView2 = args.includes("--leave-webview2");
const channel = option("--channel");
if (channel !== undefined && !/^[A-Za-z0-9_-]{1,32}$/.test(channel)) fail(`"${channel}" is not a channel name.`);
const expected = channel ? channel.toLowerCase() : "direct";

const texts = Object.fromEntries(VERSION_FILES.map((file) => [file, readFileSync(join(root, file), "utf8")]));
const version = versionsFrom(texts)["Cargo.toml"];
const tauri = JSON.parse(texts["apps/desktop/src-tauri/tauri.conf.json"]);

// The installer to try: the one given, else the newest one built.
const targetDir = resolve(process.env.CARGO_TARGET_DIR || join(root, "target"));
const valueOptions = new Set(["--channel", "--work"]);
const given = args.find((arg, at) => !arg.startsWith("--") && !valueOptions.has(args[at - 1]));
function newest(folder, pattern) {
  if (!existsSync(folder)) return null;
  const found = readdirSync(folder)
    .filter((name) => pattern.test(name))
    .map((name) => join(folder, name))
    .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
  return found[0] ?? null;
}
const installer = given
  ? resolve(given)
  : (newest(join(root, "release", version), /_windows-setup\.exe$/) ?? newest(join(targetDir, "release", "bundle", "nsis"), /_x64-setup\.exe$/));
if (!installer || !existsSync(installer)) fail("no installer found. Build one first: pnpm build");

const sandboxExe = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "WindowsSandbox.exe");
if (!existsSync(sandboxExe)) fail('Windows Sandbox is not enabled. Turn on the "Windows Sandbox" feature in Windows Features.');

const work = resolve(option("--work") ?? join(targetDir, "installer-sandbox"));
// Only what this script puts there is cleared: its in/ and out/ folders and the sandbox file.
// Anything else in a --work folder is left alone.
const inside = (path, folder) => {
  const rel = relative(folder, path);
  return rel === "" || (!rel.startsWith("..") && !isAbsolute(rel));
};
if (inside(root, work)) fail(`--work ${work} holds the repository; name a folder of its own.`);
if (inside(installer, join(work, "in"))) fail(`the installer is inside ${join(work, "in")}, which this script clears; copy it elsewhere or name another --work folder.`);
for (const name of ["in", "out"]) rmSync(join(work, name), { recursive: true, force: true });
rmSync(join(work, "trial.wsb"), { force: true });
mkdirSync(join(work, "in"), { recursive: true });
mkdirSync(join(work, "out"), { recursive: true });
copyFileSync(installer, join(work, "in", "setup.exe"));

const quote = (text) => `'${String(text).replace(/'/g, "''")}'`;
const script = String.raw`
$ErrorActionPreference = 'Stop'
$result = [ordered]@{ steps = @() }
function Step($stepName, $block) {
  try { $value = & $block; $script:result.steps += [ordered]@{ step = $stepName; ok = $true; detail = "$value" } }
  catch { $script:result.steps += [ordered]@{ step = $stepName; ok = $false; detail = "$($_.Exception.Message)" }; throw }
}
function Files($folder) {
  if (-not (Test-Path $folder)) { return $null }
  $all = @(Get-ChildItem -Recurse -File -Force $folder)
  [ordered]@{ count = $all.Count; top = @(Get-ChildItem -Force $folder | ForEach-Object { $_.Name }) }
}
function Capture($path) {
  # A picture of the screen, for the record of what the app showed.
  try {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
  } catch { }
}
function Database() { @(Get-ChildItem $local -Filter 'claudecodetoys.db*' -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) }
function Snapshot() {
  [ordered]@{
    installFolder = if (Test-Path $script:installDir) { @(Get-ChildItem -Recurse -File -Force $script:installDir | ForEach-Object { $_.FullName.Substring($script:installDir.Length + 1) }) } else { $null }
    appsAndFeaturesEntry = Test-Path $uninstallKey
    installerRegistryKey = Test-Path $productKey
    startMenuShortcut = Test-Path $startMenuLink
    desktopShortcut = Test-Path $desktopLink
    roamingData = Files $roaming
    localData = Files $local
  }
}
$product = __PRODUCT__
$id = __APP_ID__
$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$product"
$productKey = "HKCU:\Software\" + __PUBLISHER__ + "\$product"
$roaming = Join-Path $env:APPDATA $id
$local = Join-Path $env:LOCALAPPDATA $id
$installDir = Join-Path $env:LOCALAPPDATA $product
$startMenuLink = Join-Path ([Environment]::GetFolderPath('Programs')) "$product.lnk"
$desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) "$product.lnk"
$installerArgs = @('/S') + @(__CHANNEL_ARGS__)
try {
  $work = Join-Path $env:TEMP 'cct'
  New-Item -ItemType Directory -Force $work | Out-Null
  $setup = Join-Path $work 'setup.exe'
  Copy-Item 'C:\cct\in\setup.exe' $setup
  $result.installerArguments = "$installerArgs"
  # What the WebView2 runtime looks like here. The installer adds it only when none is registered.
  $wvKey = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
  $wvStateKey = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\ClientState\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
  $wvFolder = 'C:\Program Files (x86)\Microsoft\EdgeWebView\Application'
  $wv = Get-ItemProperty $wvKey -ErrorAction SilentlyContinue
  $wvState = Get-ItemProperty $wvStateKey -ErrorAction SilentlyContinue
  $installed = @(Get-ChildItem $wvFolder -Directory -ErrorAction SilentlyContinue | Where-Object { Test-Path (Join-Path $_.FullName 'msedgewebview2.exe') } | ForEach-Object { $_.Name })
  $result.webview2 = [ordered]@{
    registeredVersion = $wv.pv
    registeredFolder = $wvState.EBWebView
    installedVersions = $installed
    registrationMatches = ($installed -contains $wv.pv) -and [bool]$wvState.EBWebView -and (Test-Path "$($wvState.EBWebView)\msedgewebview2.exe")
  }
  # Windows Sandbox can register one WebView2 version while holding the files of a newer one, once
  # the host has updated it; no web view can then start. Unless asked not to, the trial registers
  # the version that is there, as an up-to-date computer has it, and records that it did.
  if (__FIX_WEBVIEW2__ -and $wv.pv -and -not $result.webview2.registrationMatches -and $installed.Count -gt 0) {
    $newest = $installed | Sort-Object { [version]$_ } | Select-Object -Last 1
    Set-ItemProperty $wvKey -Name pv -Value $newest
    if (Test-Path $wvStateKey) {
      Set-ItemProperty $wvStateKey -Name pv -Value $newest
      Set-ItemProperty $wvStateKey -Name EBWebView -Value (Join-Path $wvFolder $newest)
    }
    $result.webview2.correctedTo = $newest
  }

  Step 'install silently for this user' {
    $p = Start-Process -FilePath $setup -ArgumentList $installerArgs -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "the installer exited with code $($p.ExitCode)" }
    if (-not (Test-Path $uninstallKey)) { throw 'nothing was added to Apps and Features' }
    'exit code 0'
  }
  $entry = Get-ItemProperty $uninstallKey
  $script:installDir = "$($entry.InstallLocation)".Trim('"')
  $result.appsAndFeatures = [ordered]@{
    displayName = $entry.DisplayName; displayVersion = $entry.DisplayVersion; publisher = $entry.Publisher
    installLocation = $script:installDir; uninstallString = $entry.UninstallString; mainBinaryName = $entry.MainBinaryName
    urlInfoAbout = $entry.URLInfoAbout; estimatedSizeKB = $entry.EstimatedSize
  }
  $result.underLocalAppData = $script:installDir.StartsWith($env:LOCALAPPDATA, [StringComparison]::OrdinalIgnoreCase)
  $exe = Join-Path $script:installDir $entry.MainBinaryName
  $marker = Join-Path $script:installDir 'install-channel'
  $result.marker = if (Test-Path $marker) { (Get-Content -Raw $marker).Trim() } else { $null }
  $bytes = [IO.File]::ReadAllBytes($exe)
  $result.bundleType = if ([Text.Encoding]::ASCII.GetString($bytes) -match '__TAURI_BUNDLE_TYPE_VAR_([A-Z]{3})') { $Matches[1] } else { $null }
  $result.afterInstall = Snapshot
  $result.licenceFiles = @(Get-ChildItem -File (Join-Path $script:installDir 'licences') -ErrorAction SilentlyContinue | ForEach-Object { $_.Name } | Sort-Object)

  $processName = [IO.Path]::GetFileNameWithoutExtension($exe)
  $script:started = Get-Date
  Step 'start the app' {
    # Its error output is kept: a crash at start says why there, and nowhere else.
    $script:launch = Start-Process -FilePath $exe -PassThru -RedirectStandardError 'C:\cct\out\app-stderr.txt' -RedirectStandardOutput 'C:\cct\out\app-stdout.txt'
    $deadline = (Get-Date).AddSeconds(60)
    do { Start-Sleep -Seconds 2; $script:proc = Get-Process -Name $processName -ErrorAction SilentlyContinue | Select-Object -First 1 } until ($script:proc -or $script:launch.HasExited -or (Get-Date) -gt $deadline)
    if (-not $script:proc) {
      $how = if ($script:launch.HasExited) { "it exited with code $($script:launch.ExitCode)" } else { 'no process after 60 seconds' }
      throw "the app did not start: $how"
    }
    $script:proc.Path
  }
  Start-Sleep -Seconds 15
  Capture 'C:\cct\out\screen-after-start.png'
  $proc = Get-Process -Name $processName -ErrorAction SilentlyContinue | Select-Object -First 1
  $result.runningAfter15s = [bool]$proc
  $result.windowTitle = if ($proc) { $proc.MainWindowTitle } else { $null }
  $result.webviewProcesses = @(Get-Process -Name 'msedgewebview2' -ErrorAction SilentlyContinue).Count
  # The app's own log; its start line names the install channel.
  $log = Get-ChildItem -Recurse -File -Filter 'claudecodetoys*.log' $local -ErrorAction SilentlyContinue | Select-Object -First 1
  $result.logFile = if ($log) { $log.FullName } else { $null }
  $result.logLines = @(if ($log) { Get-Content $log.FullName -TotalCount 12 | ForEach-Object { [string]$_ } })
  $result.reportedChannel = if ("$($result.logLines)" -match 'channel="?([a-z-]+)') { $Matches[1] } else { $null }

  Step 'close the window' {
    $null = $proc.CloseMainWindow()
    if ($proc.WaitForExit(15000)) { 'the app exited' } else { Stop-Process -Id $proc.Id -Force; 'still running 15 seconds after its window was closed, so it was stopped' }
  }
  Start-Sleep -Seconds 2
  $result.dataBeforeReinstall = Database

  Step 'install again over it' {
    $p = Start-Process -FilePath $setup -ArgumentList $installerArgs -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "the installer exited with code $($p.ExitCode)" }
    if (-not (Test-Path $exe)) { throw 'the app is missing after the second install' }
    "exit code 0; marker now '$((Get-Content -Raw $marker).Trim())'"
  }
  $result.dataAfterReinstall = Database

  Step 'uninstall silently' {
    $null = Start-Process -FilePath (Join-Path $script:installDir 'uninstall.exe') -ArgumentList '/S' -Wait -PassThru
    # The uninstaller hands over to a copy of itself in the temporary folder; wait for that copy.
    $deadline = (Get-Date).AddSeconds(90)
    while (((Test-Path $uninstallKey) -or (Test-Path $exe)) -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 2 }
    if (Test-Path $uninstallKey) { throw 'still listed in Apps and Features after 90 seconds' }
    if (Test-Path $exe) { throw 'the program file is still there after 90 seconds' }
    'removed'
  }
  Start-Sleep -Seconds 3
  $result.afterUninstall = Snapshot
  $result.ok = $true
} catch {
  $result.ok = $false
  $result.error = "$($_.Exception.Message)"
}
# Errors Windows recorded while the trial ran, such as a program that crashed.
if ($script:started) {
  $result.errorEvents = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Level = 2; StartTime = $script:started } -ErrorAction SilentlyContinue |
    Select-Object -First 5 | ForEach-Object { "$($_.ProviderName) $($_.Id): $(($_.Message -split "\r?\n")[0..6] -join ' | ')" })
}
$result.appErrorOutput = if (Test-Path 'C:\cct\out\app-stderr.txt') { "$(Get-Content -Raw 'C:\cct\out\app-stderr.txt')".Trim() } else { $null }
$result.windows = (Get-CimInstance Win32_OperatingSystem).Version
$result | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 'C:\cct\out\result.json'
`
  .replace(/__PRODUCT__/g, quote(PRODUCT))
  .replace(/__APP_ID__/g, quote(tauri.identifier))
  .replace(/__PUBLISHER__/g, quote(tauri.bundle?.publisher ?? "r44gh4v"))
  .replace(/__CHANNEL_ARGS__/g, channel ? quote(`/CHANNEL=${channel}`) : "")
  .replace(/__FIX_WEBVIEW2__/g, leaveWebView2 ? "$false" : "$true");
writeFileSync(join(work, "in", "run.ps1"), script.trimStart());

const folder = (host, sandbox, readOnly) =>
  `    <MappedFolder><HostFolder>${host}</HostFolder><SandboxFolder>${sandbox}</SandboxFolder><ReadOnly>${readOnly}</ReadOnly></MappedFolder>`;
const wsb = [
  "<Configuration>",
  "  <Networking>Disable</Networking>",
  "  <MemoryInMB>4096</MemoryInMB>",
  "  <ClipboardRedirection>Disable</ClipboardRedirection>",
  "  <PrinterRedirection>Disable</PrinterRedirection>",
  "  <MappedFolders>",
  folder(join(work, "in"), "C:\\cct\\in", true),
  folder(join(work, "out"), "C:\\cct\\out", false),
  "  </MappedFolders>",
  "  <LogonCommand><Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\\cct\\in\\run.ps1</Command></LogonCommand>",
  "</Configuration>",
  "",
].join("\r\n");
const wsbPath = join(work, "trial.wsb");
writeFileSync(wsbPath, wsb);

/** Closing the sandbox discards everything in it. Done however this script ends. */
function closeSandbox() {
  if (keepOpen) return;
  for (const image of ["WindowsSandboxRemoteSession.exe", "WindowsSandboxClient.exe", "WindowsSandboxServer.exe", "WindowsSandbox.exe"]) {
    try {
      execFileSync("taskkill", ["/F", "/IM", image], { stdio: "ignore" });
    } catch {
      // Not running under that name on this Windows version.
    }
  }
}
process.on("exit", closeSandbox);

console.log(`starting Windows Sandbox with ${installer}${channel ? ` /CHANNEL=${channel}` : ""}`);
spawn(sandboxExe, [wsbPath], { detached: true, stdio: "ignore" }).unref();

const resultPath = join(work, "out", "result.json");
const deadline = Date.now() + 10 * 60_000;
while (!existsSync(resultPath)) {
  if (Date.now() > deadline) {
    // Left open: its window may show what went wrong.
    process.off("exit", closeSandbox);
    fail(`no result after 10 minutes. The sandbox window may show why; close it when done. Files are in ${work}`);
  }
  await new Promise((done) => setTimeout(done, 3000));
}
await new Promise((done) => setTimeout(done, 1000));
const result = JSON.parse(readFileSync(resultPath, "utf8").replace(/^\uFEFF/, ""));

for (const step of result.steps ?? []) console.log(`${step.ok ? "ok  " : "FAIL"}  ${step.step}: ${String(step.detail).slice(0, 160)}`);
const { steps: _steps, logLines, ...summary } = result;
console.log(JSON.stringify(summary, null, 2));
// PowerShell writes a list of one as a single value.
const lines = [].concat(logLines ?? []);
if (lines.length > 0) console.log(`log, first lines:\n  ${lines.join("\n  ")}`);

const checks = [
  [result.ok === true, "every step finished"],
  [result.underLocalAppData === true, "installed under the user's own AppData, so no administrator rights were needed"],
  [[].concat(result.licenceFiles ?? []).join() === "LICENSE.txt,NOTICE.txt,THIRD_PARTY_NOTICES.txt", "the license texts are in the licences folder"],
  [result.marker?.toLowerCase() === expected, `the installer recorded the channel "${expected}" (found "${result.marker}")`],
  [result.reportedChannel === expected, `the app reported the channel "${expected}" (found "${result.reportedChannel}")`],
  [result.windowTitle === tauri.productName && !result.appErrorOutput, `the app's window opened (title "${result.windowTitle}"${result.appErrorOutput ? `; error output: ${result.appErrorOutput.split("\n")[0]}` : ""})`],
  [result.afterUninstall && result.afterUninstall.installFolder === null && !result.afterUninstall.appsAndFeaturesEntry, "the uninstaller removed the program and its Apps and Features entry"],
];
for (const [passed, what] of checks) console.log(`${passed ? "ok  " : "FAIL"}  ${what}`);

process.exit(checks.every(([passed]) => passed) ? 0 : 1);
