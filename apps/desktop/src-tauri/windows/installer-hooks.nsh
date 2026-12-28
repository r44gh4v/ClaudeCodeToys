; Additions to the Windows installer that Tauri generates. tauri.conf.json
; names this file under bundle > windows > nsis > installerHooks.
;
; The installer records how this copy arrived in a file named
; install-channel beside the executable. The app reads it to decide how
; updates reach it (docs/specs/update-management.md):
;
;   ClaudeCodeToys_<version>_windows-setup.exe                  writes "direct"
;   ClaudeCodeToys_<version>_windows-setup.exe /CHANNEL=winget  writes "winget"
;
; The value is written as given. The app reads names it does not know as
; "unknown", which never updates itself, so a mistyped switch is safe.
;
; One installer serves x64 and ARM64 PCs. Tauri packs the x64 program; when an
; ARM64 program has been built as well (tauri build --target
; aarch64-pc-windows-msvc --no-bundle), it is packed too and replaces the x64
; one on an ARM64 PC. A release sets CCT_REQUIRE_ARM64=1, so that an installer
; without it cannot be made by mistake.

!include "x64.nsh"

!define CCT_ARM64_EXE "${__FILEDIR__}\..\..\..\..\target\aarch64-pc-windows-msvc\release\ClaudeCodeToys.exe"
!if /FileExists "${CCT_ARM64_EXE}"
  !define CCT_HAS_ARM64
!else
  !if "$%CCT_REQUIRE_ARM64%" == "1"
    !error "CCT_REQUIRE_ARM64 is set, but there is no ARM64 program at ${CCT_ARM64_EXE}"
  !endif
!endif

!macro NSIS_HOOK_POSTINSTALL
  !ifdef CCT_HAS_ARM64
    ${If} ${IsNativeARM64}
      SetOutPath $INSTDIR
      File "/oname=${MAINBINARYNAME}.exe" "${CCT_ARM64_EXE}"
    ${EndIf}
  !endif
  ; Microsoft's WebView2 setup program, which the installer carries. When the
  ; runtime is missing it is unpacked here to be run, and it is left behind.
  Delete "$TEMP\MicrosoftEdgeWebview2Setup.exe"

  Push $R0
  Push $R1
  ClearErrors
  ${GetOptions} $CMDLINE "/CHANNEL=" $R0
  ${If} ${Errors}
  ${OrIf} $R0 == ""
    StrCpy $R0 "direct"
  ${EndIf}
  ClearErrors
  FileOpen $R1 "$INSTDIR\install-channel" w
  ${If} ${Errors}
    DetailPrint "Could not record how ClaudeCodeToys was installed. It will treat the installation as unknown and leave updating to you."
  ${Else}
    FileWrite $R1 "$R0$\r$\n"
    FileClose $R1
    DetailPrint "Installed as: $R0"
  ${EndIf}
  Pop $R1
  Pop $R0
!macroend

; "Delete the application data" in the uninstaller. The template removes the data
; folders with RMDir /r, which goes through a link and deletes what it leads to.
; The app's own removal (--purge-data) removes a link and never what it points
; to, so it does the work here, and the box is then cleared so that the template's
; removal does not run. The registry values the template removes along with the
; folders are removed by NSIS_HOOK_POSTUNINSTALL.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; The template looks for a running app only after this hook, and nothing may
    ; be removed while it runs: ask and close it, or stop, as the template does.
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    Push $R0
    Push $R1
    ; With nobody at the screen, nothing may wait for a click.
    StrCpy $R1 ""
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      StrCpy $R1 " --quiet"
    ${EndIf}
    ClearErrors
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --purge-data$R1' $R0
    ${If} ${Errors}
      StrCpy $R0 "-1"
    ${EndIf}
    ${If} $R0 <> 0
      DetailPrint "Some of your ClaudeCodeToys settings and history could not be removed."
      ; With a window, the program has said what is left and ended with 1. Any
      ; other end means that it could not say anything.
      ${If} $R0 <> 1
      ${AndIf} $R1 == ""
        MessageBox MB_OK|MB_ICONEXCLAMATION "ClaudeCodeToys could not remove its settings and history. They are in $LOCALAPPDATA\${BUNDLEID}. Delete that folder yourself." /SD IDOK
      ${EndIf}
    ${EndIf}
    Pop $R1
    Pop $R0
    StrCpy $DeleteAppDataCheckboxState 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; The marker goes last: this hook runs only once the uninstall has got
  ; past the check for a running app, which can still cancel it. Removing it
  ; earlier would leave a copy that stays installed without its channel.
  ; The installation folder is then empty and is removed as well.
  Delete "$INSTDIR\install-channel"
  RMDir "$INSTDIR"
  ; The installer's own note of where it installed. An update keeps it.
  ${If} $UpdateMode <> 1
    DeleteRegKey HKCU "Software\${MANUFACTURER}\${PRODUCTNAME}"
    DeleteRegKey /ifempty HKCU "Software\${MANUFACTURER}"
  ${EndIf}
  ; Settings, history and logs live outside the installation folder and
  ; stay unless "Delete the application data" was ticked.
  ${If} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}\*.*"
    DetailPrint "Your ClaudeCodeToys settings and history are kept in $LOCALAPPDATA\${BUNDLEID}. Delete that folder to remove them."
  ${EndIf}
  ${If} ${FileExists} "$APPDATA\${BUNDLEID}\*.*"
    DetailPrint "Data from an earlier version is in $APPDATA\${BUNDLEID}. Delete that folder to remove it."
  ${EndIf}
!macroend
