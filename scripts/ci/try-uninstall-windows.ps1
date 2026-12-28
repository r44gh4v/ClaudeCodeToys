# Uninstalls the Windows app in the ways that matter for files that are not the app's:
# "Delete the application data" with folder links inside the data folders, a silent uninstall
# while the app runs, data that cannot be removed, and an installation into a folder that
# already holds other files. Run by .github/workflows/installers.yml.
#
# It installs and removes the app and deletes its data, so it runs only on a throwaway machine
# of GitHub's, which has a desktop for the uninstaller's window.
param([Parameter(Mandatory)][string]$Setup)

$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'this deletes the app and its data: it runs only on a throwaway GitHub machine' }
# UI Automation finds the windows and controls; window messages work them, because UI
# Automation in PowerShell offers no actions on the classic controls of an installer.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Trial -Name Window -MemberDefinition @'
[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr first, IntPtr second);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr first, IntPtr second);
'@
$WM_COMMAND = 0x0111
$BM_GETCHECK = 0x00F0
$BM_SETCHECK = 0x00F1
$TDM_CLICK_BUTTON = 0x0466
# The number of the Next, Uninstall and Close button, and of OK in a message.
$IDOK = [IntPtr]1
$Automation = [System.Windows.Automation.AutomationElement]
$Scope = [System.Windows.Automation.TreeScope]

$Setup = (Resolve-Path $Setup).Path
$dir = "$env:LOCALAPPDATA\ClaudeCodeToys"
$exe = "$dir\ClaudeCodeToys.exe"
$local = "$env:LOCALAPPDATA\io.github.r44gh4v.claudecodetoys"
# Where an earlier version kept its data, which the box removes as well.
$roaming = "$env:APPDATA\io.github.r44gh4v.claudecodetoys"
$appsEntry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ClaudeCodeToys'
$keys = 'HKCU:\Software\r44gh4v\ClaudeCodeToys', 'HKCU:\Software\r44gh4v', $appsEntry
# A person's own folder, which links inside the data folders lead to.
$outside = "$env:RUNNER_TEMP\my-notes"

function Step([string]$text) { Write-Host "`n--- $text" }

# What the block returns, as soon as it returns something.
function Wait-For([scriptblock]$look, [int]$seconds, [string]$otherwise) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ($true) {
    $found = & $look
    if ($found) { return $found }
    if ((Get-Date) -gt $deadline) { throw $otherwise }
    Start-Sleep -Milliseconds 500
  }
}

function Install-App {
  Start-Process $Setup '/S' -Wait
  if (-not (Test-Path $exe)) { throw 'the app was not installed' }
}

function Start-App {
  $app = Start-Process $exe -PassThru
  $null = Wait-For { $app.Refresh(); $app.HasExited -or $app.MainWindowHandle -ne 0 } 60 'the app showed no window'
  Start-Sleep -Seconds 10
  if ($app.HasExited) { throw "the app exited with code $($app.ExitCode)" }
  $app
}

function Close-App($app) {
  $null = $app.CloseMainWindow()
  if (-not $app.WaitForExit(15000)) { Stop-Process -Id $app.Id -Force }
  Start-Sleep -Seconds 3
}

function Add-Links {
  New-Item -ItemType Directory -Force $outside, $local, $roaming | Out-Null
  Set-Content "$outside\keep.txt" 'not the app''s'
  foreach ($link in "$local\linked", "$roaming\linked") {
    if (-not (Test-Path $link)) { New-Item -ItemType Junction -Path $link -Target $outside | Out-Null }
  }
}

function Assert-OutsideKept {
  if (-not (Test-Path "$outside\keep.txt")) { throw 'a file outside the data folder was deleted, through a link inside it' }
}

function Assert-ProgramAndKeysGone {
  foreach ($path in @($dir) + $keys) { if (Test-Path $path) { throw "$path is still there" } }
}

function Assert-DataGone {
  foreach ($path in $local, $roaming) { if (Test-Path $path) { throw "the data folder $path is still there: $((Get-ChildItem -Recurse -Force $path).Name -join ', ')" } }
}

# uninstall.exe hands over to a copy of itself in the temporary folder and ends at once.
function Get-Uninstaller { Get-Process | Where-Object { $_.Path -like '*\~nsu*' } | Select-Object -First 1 }

# A silent uninstall has nobody to press a button: it must end by itself.
function Uninstall-Silently([string[]]$arguments, [string]$uninstaller = "$dir\uninstall.exe") {
  Start-Process $uninstaller $arguments
  $null = Wait-For { -not (Test-Path $appsEntry) -and -not (Get-Uninstaller) } 120 'the silent uninstall did not end by itself'
}

function Get-Windows([int]$process) {
  $ofProcess = [System.Windows.Automation.PropertyCondition]::new($Automation::ProcessIdProperty, $process)
  $Automation::RootElement.FindAll($Scope::Children, $ofProcess)
}

# The control of that name, without the title bar's own Close button.
function Find-Control($window, [string]$name) {
  $named = [System.Windows.Automation.PropertyCondition]::new($Automation::NameProperty, $name)
  $window.FindAll($Scope::Descendants, $named) | Where-Object { $_.Current.AutomationId -ne 'Close' } | Select-Object -First 1
}

function Get-Contents($window) {
  $window.FindAll($Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }
}

# The first window of the process that has an enabled control of that name, and the control.
function Wait-Control([int]$process, [string]$name, [int]$seconds = 60) {
  try {
    Wait-For {
      foreach ($window in Get-Windows $process) {
        $control = Find-Control $window $name
        if ($control -and $control.Current.IsEnabled) { return @{ Window = $window; Control = $control } }
      }
    } $seconds "no '$name' to use"
  } catch {
    $seen = Get-Windows $process | ForEach-Object { "window '$($_.Current.Name)': $((Get-Contents $_) -join ' | ')" }
    throw "$($_.Exception.Message). Seen: $($seen -join '; ')"
  }
}

# Presses the window's Next, Uninstall or Close button.
function Press($found) {
  $window = [IntPtr]$found.Window.Current.NativeWindowHandle
  $null = [Trial.Window]::PostMessage($window, $WM_COMMAND, $IDOK, [IntPtr]::Zero)
}

# Presses OK in a message, whichever of Windows' two kinds it is.
function Close-Message($found) {
  $window = [IntPtr]$found.Window.Current.NativeWindowHandle
  $null = [Trial.Window]::PostMessage($window, $TDM_CLICK_BUTTON, $IDOK, [IntPtr]::Zero)
  $null = [Trial.Window]::PostMessage($window, $WM_COMMAND, $IDOK, [IntPtr]::Zero)
}

# The uninstaller as a person uses it: tick the box, press Uninstall, press Close.
# `$whileRemoving` sees anything that comes up in between.
function Uninstall-WithWindow([scriptblock]$whileRemoving = {}) {
  Start-Process "$dir\uninstall.exe"
  $uninstaller = Wait-For { Get-Uninstaller } 30 'the uninstaller did not start'
  $box = (Wait-Control $uninstaller.Id 'Delete the application data').Control
  $handle = [IntPtr]$box.Current.NativeWindowHandle
  $null = [Trial.Window]::SendMessage($handle, $BM_SETCHECK, [IntPtr]1, [IntPtr]::Zero)
  if ([Trial.Window]::SendMessage($handle, $BM_GETCHECK, [IntPtr]::Zero, [IntPtr]::Zero) -ne [IntPtr]1) { throw 'the box could not be ticked' }
  Press (Wait-Control $uninstaller.Id 'Uninstall')
  & $whileRemoving
  Press (Wait-Control $uninstaller.Id 'Close')
  $null = Wait-For { -not (Get-Uninstaller) } 60 'the uninstaller did not close'
}

Step 'Delete the application data, ticked in the window, with links in the data folders'
Install-App
Close-App (Start-App)
Add-Links
Uninstall-WithWindow
Assert-OutsideKept
Assert-DataGone
Assert-ProgramAndKeysGone

Step 'A silent uninstall that deletes the data while the app is running'
Install-App
$app = Start-App
Add-Links
Uninstall-Silently '/S', '/DELETEAPPDATA'
if (-not $app.WaitForExit(10000)) { throw 'the app is still running' }
Assert-OutsideKept
Assert-DataGone
Assert-ProgramAndKeysGone

Step 'A silent uninstall that cannot delete some of the data'
Install-App
$app = Start-App
# Open without sharing, so that nothing can delete it.
$held = [IO.File]::Open("$local\held.txt", 'OpenOrCreate', 'ReadWrite', 'None')
Uninstall-Silently '/S', '/DELETEAPPDATA'
if (-not (Test-Path "$local\held.txt")) { throw 'the held file is gone, so nothing was tried' }
Assert-ProgramAndKeysGone
$held.Dispose()

Step 'The same with the window: the person is told what is left, and the uninstall finishes'
Install-App
Close-App (Start-App)
$held = [IO.File]::Open("$local\held.txt", 'OpenOrCreate', 'ReadWrite', 'None')
Uninstall-WithWindow {
  $purge = Wait-For { Get-Process ClaudeCodeToys -ErrorAction SilentlyContinue | Select-Object -First 1 } 30 'the program was not asked to remove the data'
  $message = Wait-Control $purge.Id 'OK'
  $said = (Get-Contents $message.Window) -join ' '
  Write-Host $said
  if ($said -notmatch 'could not be removed' -or -not $said.Contains($local)) { throw "the message does not name what is left: $said" }
  Close-Message $message
}
if (-not (Test-Path "$local\held.txt")) { throw 'the held file is gone, so nothing was tried' }
Assert-ProgramAndKeysGone
$held.Dispose()

Step 'A silent uninstall without the box keeps the data'
Install-App
$app = Start-App
Uninstall-Silently '/S'
if (-not $app.WaitForExit(10000)) { throw 'the app is still running' }
if (-not (Test-Path "$local\logs")) { throw 'the data was deleted although nobody asked for it' }
Assert-ProgramAndKeysGone

Step 'Installing into a folder that holds other files, and removing again'
$own = "$env:RUNNER_TEMP\my-tool"
New-Item -ItemType Directory -Force $own | Out-Null
foreach ($text in 'LICENSE.txt', 'NOTICE.txt', 'THIRD_PARTY_NOTICES.txt') { Set-Content "$own\$text" "mine: $text" }
# /D= comes last and is never quoted.
Start-Process $Setup '/S', "/D=$own" -Wait
if (-not (Test-Path "$own\ClaudeCodeToys.exe")) { throw 'the app was not installed into the folder' }
Uninstall-Silently '/S' "$own\uninstall.exe"
$left = @(Get-ChildItem -Force $own | ForEach-Object Name | Sort-Object)
if (($left -join ',') -ne 'LICENSE.txt,NOTICE.txt,THIRD_PARTY_NOTICES.txt') { throw "after removal the folder holds: $($left -join ', ')" }
foreach ($text in $left) {
  if ((Get-Content -Raw "$own\$text").Trim() -ne "mine: $text") { throw "$text was overwritten" }
}

Write-Host "`nEvery case passed."
