; The dock (kromashell.exe) is a bundled sidecar, not the Tauri main binary, so the
; installer stops and starts it itself.

; Quits the dock, gives the Windows taskbar back and waits for every
; kromashell.exe (dock and watchdog) to exit, so its file can be replaced.
!macro KROMASHELL_STOP_DOCK
  ${If} ${FileExists} "$INSTDIR\kromashell.exe"
    ExecWait '"$INSTDIR\kromashell.exe" --restore'
    StrCpy $R8 0
    ${Do}
      nsis_tauri_utils::FindProcessCurrentUser "kromashell.exe"
      Pop $R9
      ${If} $R9 <> 0
        ${Break}
      ${EndIf}
      ${If} $R8 >= 50
        ; Still running after 5 s: force it, then restore the taskbar the
        ; killed watchdog can no longer restore.
        nsis_tauri_utils::KillProcessCurrentUser "kromashell.exe"
        Pop $R9
        Sleep 300
        ExecWait '"$INSTDIR\kromashell.exe" --restore'
        ${Break}
      ${EndIf}
      Sleep 100
      IntOp $R8 $R8 + 1
    ${Loop}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro KROMASHELL_STOP_DOCK
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Updates keep whatever the user chose in Settings.
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\kromashell.exe" --autostart on'
  ${EndIf}
  ; Unelevated, even if the installer was run as administrator.
  nsis_tauri_utils::RunAsUser "$INSTDIR\kromashell.exe" ""
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro KROMASHELL_STOP_DOCK
  ; Removes the logon task (and an older Run entry), which would otherwise
  ; keep pointing at the deleted kromashell.exe. Updates keep it.
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\kromashell.exe"
    ExecWait '"$INSTDIR\kromashell.exe" --autostart off'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    SetShellVarContext current
    ; Icon cache and logs are disposable; keep user-installed plugins and fonts
    ; unless the user chooses to remove application data.
    RmDir /r "$LOCALAPPDATA\KromaShell\icons"
    Delete "$LOCALAPPDATA\KromaShell\*.log"
    ; Where KromaShell remembers that it starts with Windows.
    DeleteRegKey HKCU "Software\KromaShell"
    ${If} $DeleteAppDataCheckboxState = 1
      RmDir /r "$LOCALAPPDATA\KromaShell"
      RmDir /r "$APPDATA\KromaShell"
    ${EndIf}
  ${EndIf}
!macroend
