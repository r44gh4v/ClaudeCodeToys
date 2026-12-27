#!/usr/bin/env node
// Installs and starts a test MSIX package inside Windows Sandbox and reports what happened.
// Nothing is installed or trusted on this computer: the test certificate is created, used and
// trusted only inside the sandbox, which is thrown away when it closes.
//
//   node scripts/package-msix.mjs --test
//   node scripts/try-msix-in-sandbox.mjs [path-to.msix] [--keep-open]
//
// Needs the "Windows Sandbox" feature and the Windows SDK. The sandbox has no network access.

import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fail = (message) => {
  console.error(`try-msix-in-sandbox: ${message}`);
  process.exit(1);
};
if (process.platform !== "win32") fail("Windows Sandbox only exists on Windows.");

const args = process.argv.slice(2);
const keepOpen = args.includes("--keep-open");
const msixDir = join(root, "target", "msix");
const given = args.find((arg) => !arg.startsWith("--"));
const candidates = existsSync(msixDir) ? readdirSync(msixDir).filter((name) => /_TEST-IDENTITY\.msix(bundle)?$/.test(name)) : [];
const msix = given ? resolve(given) : candidates.length > 0 ? join(msixDir, candidates.sort().at(-1)) : null;
if (!msix || !existsSync(msix)) fail("no test package found. Build one first: node scripts/package-msix.mjs --test");

const sandboxExe = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "WindowsSandbox.exe");
if (!existsSync(sandboxExe)) fail('Windows Sandbox is not enabled. Turn on the "Windows Sandbox" feature in Windows Features.');

const kits = join(process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)", "Windows Kits", "10", "bin");
const sdkVersion = readdirSync(kits)
  .filter((name) => existsSync(join(kits, name, "x64", "signtool.exe")))
  .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }))
  .at(-1);
if (!sdkVersion) fail("signtool.exe from the Windows SDK was not found.");
const sdk = join(kits, sdkVersion, "x64");

const appIdentifier = JSON.parse(readFileSync(join(root, "apps", "desktop", "src-tauri", "tauri.conf.json"), "utf8")).identifier;

// The package's publisher decides the subject the test certificate must have.
const identity = JSON.parse(readFileSync(join(root, "packaging", "msix", "identity.example.json"), "utf8"));

const work = join(root, "target", "msix", "sandbox");
rmSync(work, { recursive: true, force: true });
mkdirSync(join(work, "in"), { recursive: true });
mkdirSync(join(work, "out"), { recursive: true });
// Windows tells a bundle from a single package by the file's ending.
const packageName = msix.endsWith(".msixbundle") ? "app.msixbundle" : "app.msix";
copyFileSync(msix, join(work, "in", packageName));

const script = String.raw`
$ErrorActionPreference = 'Stop'
$result = [ordered]@{ steps = @() }
function Step($name, $block) {
  try { $value = & $block; $script:result.steps += [ordered]@{ step = $name; ok = $true; detail = "$value" } }
  catch { $script:result.steps += [ordered]@{ step = $name; ok = $false; detail = "$($_.Exception.Message)" }; throw }
}
try {
  $work = Join-Path $env:TEMP 'cct'
  New-Item -ItemType Directory -Force $work | Out-Null
  Copy-Item 'C:\cct\in\__PACKAGE__' (Join-Path $work '__PACKAGE__')
  $package = Join-Path $work '__PACKAGE__'

  Step 'create a test certificate inside the sandbox' {
    $script:cert = New-SelfSignedCertificate -Type Custom -Subject '__PUBLISHER__' -KeyUsage DigitalSignature -FriendlyName 'ClaudeCodeToys sandbox test' -CertStoreLocation 'Cert:\CurrentUser\My' -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    $script:cert.Thumbprint
  }
  Step 'trust it inside the sandbox' {
    $cer = Join-Path $work 'test.cer'
    Export-Certificate -Cert $script:cert -FilePath $cer | Out-Null
    (Import-Certificate -FilePath $cer -CertStoreLocation 'Cert:\LocalMachine\TrustedPeople').Thumbprint
  }
  Step 'sign the package' {
    $out = & 'C:\cct\sdk\signtool.exe' sign /fd SHA256 /sha1 $script:cert.Thumbprint $package 2>&1
    if ($LASTEXITCODE -ne 0) { throw "signtool: $out" }
    'signed'
  }
  Step 'install the package' {
    Add-AppxPackage -Path $package
    $script:pkg = Get-AppxPackage -Name '__IDENTITY__'
    if (-not $script:pkg) { throw 'the package is not listed after installing' }
    $script:pkg.PackageFullName
  }
  $result.installLocation = $pkg.InstallLocation
  $result.packageFamilyName = $pkg.PackageFamilyName
  $result.version = "$($pkg.Version)"
  $result.signatureKind = "$($pkg.SignatureKind)"

  Step 'start the app' {
    Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!App"
    $deadline = (Get-Date).AddSeconds(60)
    do { Start-Sleep -Seconds 2; $script:proc = Get-Process -Name 'ClaudeCodeToys' -ErrorAction SilentlyContinue | Select-Object -First 1 } until ($script:proc -or (Get-Date) -gt $deadline)
    if (-not $script:proc) { throw 'the process did not appear within 60 seconds' }
    $script:proc.Path
  }
  Start-Sleep -Seconds 15
  $proc = Get-Process -Name 'ClaudeCodeToys' -ErrorAction SilentlyContinue | Select-Object -First 1
  $result.stillRunningAfter15s = [bool]$proc
  $result.windowTitle = if ($proc) { $proc.MainWindowTitle } else { $null }
  $result.webviewProcesses = @(Get-Process -Name 'msedgewebview2' -ErrorAction SilentlyContinue).Count

  # Where did the app's own data end up? Packaged apps get new AppData files redirected.
  $id = '__APP_ID__'
  $places = [ordered]@{
    realRoaming     = Join-Path $env:APPDATA $id
    realLocal       = Join-Path $env:LOCALAPPDATA $id
    packagedRoaming = Join-Path $env:LOCALAPPDATA "Packages\$($pkg.PackageFamilyName)\LocalCache\Roaming\$id"
    packagedLocal   = Join-Path $env:LOCALAPPDATA "Packages\$($pkg.PackageFamilyName)\LocalCache\Local\$id"
    packageState    = Join-Path $env:LOCALAPPDATA "Packages\$($pkg.PackageFamilyName)\LocalState"
  }
  $result.dataFolders = [ordered]@{}
  foreach ($place in $places.GetEnumerator()) {
    $files = if (Test-Path $place.Value) { @(Get-ChildItem -Recurse -File $place.Value | ForEach-Object { $_.FullName.Substring($place.Value.Length + 1) }) } else { $null }
    $result.dataFolders[$place.Key] = [ordered]@{ path = $place.Value; files = $files }
  }
  # The app's own log, not the WebView's. Its first line names the install channel.
  $log = Get-ChildItem -Recurse -File -Filter 'claudecodetoys*.log' ($places.packageState, $places.packagedLocal, $places.realLocal, $places.packagedRoaming, $places.realRoaming | Where-Object { Test-Path $_ }) -ErrorAction SilentlyContinue | Select-Object -First 1
  $result.logFile = if ($log) { $log.FullName } else { $null }
  $result.logLines = if ($log) { @(Get-Content $log.FullName -TotalCount 20 | ForEach-Object { [string]$_ }) } else { @() }
  $result.reportedChannel = if ("$($result.logLines)" -match 'channel="?([a-z-]+)') { $Matches[1] } else { $null }

  Step 'uninstall the package' {
    Get-Process -Name 'ClaudeCodeToys' -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2
    Remove-AppxPackage -Package $pkg.PackageFullName
    if (Get-AppxPackage -Name '__IDENTITY__') { throw 'still listed after uninstalling' }
    'removed'
  }
  $result.dataLeftAfterUninstall = [ordered]@{}
  foreach ($place in $places.GetEnumerator()) { $result.dataLeftAfterUninstall[$place.Key] = Test-Path $place.Value }
  $result.ok = $true
} catch {
  $result.ok = $false
  $result.error = "$($_.Exception.Message)"
}
$result.windows = (Get-CimInstance Win32_OperatingSystem).Version
$result | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 'C:\cct\out\result.json'
`
  .replace(/__PUBLISHER__/g, identity.publisher.replace(/'/g, "''"))
  .replace(/__IDENTITY__/g, identity.identityName.replace(/'/g, "''"))
  .replace(/__APP_ID__/g, appIdentifier)
  .replace(/__PACKAGE__/g, packageName);
writeFileSync(join(work, "in", "run.ps1"), script.trimStart());

const folder = (host, sandbox, readOnly) =>
  `    <MappedFolder><HostFolder>${host}</HostFolder><SandboxFolder>${sandbox}</SandboxFolder><ReadOnly>${readOnly}</ReadOnly></MappedFolder>`;
const wsb = [
  "<Configuration>",
  "  <Networking>Disable</Networking>",
  "  <MappedFolders>",
  folder(join(work, "in"), "C:\\cct\\in", true),
  folder(join(work, "out"), "C:\\cct\\out", false),
  folder(sdk, "C:\\cct\\sdk", true),
  "  </MappedFolders>",
  "  <LogonCommand><Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\\cct\\in\\run.ps1</Command></LogonCommand>",
  "</Configuration>",
  "",
].join("\r\n");
const wsbPath = join(work, "trial.wsb");
writeFileSync(wsbPath, wsb);

console.log(`starting Windows Sandbox with ${msix}`);
spawn(sandboxExe, [wsbPath], { detached: true, stdio: "ignore" }).unref();

const resultPath = join(work, "out", "result.json");
const deadline = Date.now() + 8 * 60_000;
while (!existsSync(resultPath)) {
  if (Date.now() > deadline) fail(`no result after 8 minutes. The sandbox window may show why. Files are in ${work}`);
  await new Promise((done) => setTimeout(done, 3000));
}
await new Promise((done) => setTimeout(done, 1000));
const result = JSON.parse(readFileSync(resultPath, "utf8").replace(/^\uFEFF/, ""));
for (const step of result.steps ?? []) console.log(`${step.ok ? "ok  " : "FAIL"}  ${step.step}: ${String(step.detail).slice(0, 160)}`);
const { steps: _steps, dataFolders, ...summary } = result;
console.log(JSON.stringify(summary, null, 2));
for (const [name, place] of Object.entries(dataFolders ?? {})) {
  console.log(`${name}: ${place.files === null ? "absent" : `${place.files.length} files, e.g. ${place.files.slice(0, 3).join(", ")}`}`);
}

if (!keepOpen) {
  // Closing the sandbox discards everything in it.
  for (const image of ["WindowsSandboxRemoteSession.exe", "WindowsSandboxClient.exe", "WindowsSandboxServer.exe", "WindowsSandbox.exe"]) {
    try {
      execFileSync("taskkill", ["/F", "/IM", image], { stdio: "ignore" });
    } catch {
      // Not running under that name on this Windows version.
    }
  }
}
process.exit(result.ok ? 0 : 1);
