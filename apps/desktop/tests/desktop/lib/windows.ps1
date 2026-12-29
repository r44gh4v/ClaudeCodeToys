# Answers questions about windows and processes, one JSON request per line.
# Windows are reached with window messages only, so no real mouse or keyboard
# input is needed and nothing has to be in the foreground.
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Win {
    delegate bool Visit(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int most);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder text, int most);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr window);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr w, string l);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr SendNumber(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr window, int command);
    [DllImport("user32.dll")] public static extern void SwitchToThisWindow(IntPtr window, bool altTab);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr window, uint message, IntPtr w, string l, uint flags, uint milliseconds, out IntPtr result);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr window, int attribute, out int value, int size);

    static string Text(IntPtr window) { var text = new StringBuilder(1024); GetWindowText(window, text, 1024); return text.ToString(); }
    static string Kind(IntPtr window) { var text = new StringBuilder(256); GetClassName(window, text, 256); return text.ToString(); }

    public static List<object[]> Top(uint process) {
        var found = new List<object[]>();
        EnumWindows((window, data) => {
            uint owner; GetWindowThreadProcessId(window, out owner);
            if (owner == process && IsWindowVisible(window)) found.Add(new object[] { window.ToInt64(), Text(window), Kind(window), IsIconic(window) });
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static List<object[]> Inside(IntPtr parent) {
        var found = new List<object[]>();
        EnumChildWindows(parent, (window, data) => {
            found.Add(new object[] { window.ToInt64(), Text(window), Kind(window), GetDlgCtrlID(window), IsWindowVisible(window) });
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@

function Invoke-Request($r) {
  switch ($r.op) {
    'windows' {
      $list = foreach ($w in [Win]::Top($r.pid)) { @{ id = $w[0]; title = $w[1]; dialog = ($w[2] -eq '#32770'); minimised = $w[3] } }
      return , @($list)
    }
    'close' { return [Win]::PostMessage([IntPtr]$r.id, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
    'show' {
      [void][Win]::ShowWindowAsync([IntPtr]$r.id, $r.command)
      # Restoring alone does not give the window the focus back when another program asks.
      if ($r.command -eq 9) { Start-Sleep -Milliseconds 300; [Win]::SwitchToThisWindow([IntPtr]$r.id, $true) }
      return $true
    }
    'theme' {
      # DWMWA_USE_IMMERSIVE_DARK_MODE: whether the title bar is drawn dark.
      $dark = 0
      if ([Win]::DwmGetWindowAttribute([IntPtr]$r.id, 20, [ref]$dark, 4) -ne 0) { return $null }
      if ($dark) { return 'dark' } else { return 'light' }
    }
    'system-theme' {
      $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
      if (-not (Test-Path $key)) { [void](New-Item -Path $key -Force) }
      $before = (Get-ItemProperty -Path $key).AppsUseLightTheme
      if ($null -eq $r.light) { Remove-ItemProperty -Path $key -Name AppsUseLightTheme -ErrorAction SilentlyContinue }
      else { [void](New-ItemProperty -Path $key -Name AppsUseLightTheme -Value ([int]$r.light) -PropertyType DWord -Force) }
      # WM_SETTINGCHANGE to every window, as the system's own settings send it.
      $answer = [IntPtr]::Zero
      [void][Win]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 5000, [ref]$answer)
      return $before
    }
    'dialog' {
      # WM_ACTIVATE first: a dialog that never had the focus ignores clicks.
      $dialog = [IntPtr]$r.id
      [void][Win]::PostMessage($dialog, 0x6, [IntPtr]1, [IntPtr]::Zero)
      $inside = @([Win]::Inside($dialog))
      if ($null -ne $r.text) {
        $boxes = @($inside | Where-Object { $_[2] -eq 'Edit' -and $_[4] })
        $box = @($boxes | Where-Object { $_[3] -in 1001, 1148, 1152 }) + $boxes | Select-Object -First 1
        if (-not $box) { throw 'the dialog has no box to type into' }
        # Select all and replace, which tells the dialog that the text changed, as typing does.
        [void][Win]::SendNumber([IntPtr]$box[0], 0xB1, [IntPtr]::Zero, [IntPtr](-1))
        [void][Win]::SendMessage([IntPtr]$box[0], 0xC2, [IntPtr]1, $r.text)
      }
      $button = $inside | Where-Object { $_[2] -eq 'Button' -and ($_[1] -replace '&', '') -eq $r.button } | Select-Object -First 1
      if ($button) { return [Win]::PostMessage([IntPtr]$button[0], 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) }
      $command = if ($r.cancel) { 2 } else { 1 }
      return [Win]::PostMessage($dialog, 0x111, [IntPtr]$command, [IntPtr]::Zero)
    }
    'processes' {
      $epoch = [DateTime]::new(1970, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)
      $list = foreach ($p in Get-CimInstance Win32_Process) {
        $born = if ($p.CreationDate) { ($p.CreationDate.ToUniversalTime() - $epoch).TotalMilliseconds } else { 0 }
        @{ pid = $p.ProcessId; ppid = $p.ParentProcessId; name = $p.Name; born = $born }
      }
      return , @($list)
    }
    'using' {
      $list = foreach ($p in Get-CimInstance Win32_Process) { if ($p.CommandLine -and $p.CommandLine.IndexOf($r.folder, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $p.ProcessId } }
      return , @($list)
    }
  }
  throw "unknown request $($r.op)"
}

while ($null -ne ($line = [Console]::In.ReadLine())) {
  try { $reply = @{ ok = (Invoke-Request (ConvertFrom-Json $line)) } }
  catch { $reply = @{ error = "$_" } }
  [Console]::Out.WriteLine((ConvertTo-Json $reply -Compress -Depth 5))
}
