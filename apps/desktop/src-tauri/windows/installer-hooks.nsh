; Additions to the Windows installer that Tauri generates. tauri.conf.json
; names this file under bundle > windows > nsis > installerHooks.
;
; The installer records how this copy arrived in a file named
; install-channel beside the executable. The app reads it to decide how
; updates reach it (docs/specs/update-management.md):
;
;   ClaudeCodeToys_<version>_windows_x64-setup.exe                  writes "direct"
;   ClaudeCodeToys_<version>_windows_x64-setup.exe /CHANNEL=winget  writes "winget"
;
; The value is written as given. The app reads names it does not know as
; "unknown", which never updates itself, so a mistyped switch is safe.

!macro NSIS_HOOK_POSTINSTALL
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

!macro NSIS_HOOK_POSTUNINSTALL
  ; The marker goes last: this hook runs only once the uninstall has got
  ; past the check for a running app, which can still cancel it. Removing it
  ; earlier would leave a copy that stays installed without its channel.
  ; The installation folder is then empty and is removed as well.
  Delete "$INSTDIR\install-channel"
  RMDir "$INSTDIR"
  ; Settings, history and logs live outside the installation folder and
  ; stay unless "Delete the application data" was ticked.
  ${If} ${FileExists} "$APPDATA\${BUNDLEID}\*.*"
    DetailPrint "Your ClaudeCodeToys settings and history are kept in $APPDATA\${BUNDLEID}. Delete that folder to remove them."
  ${EndIf}
!macroend
