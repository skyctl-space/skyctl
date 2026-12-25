; The server is a process of its own that may be recording: an installer run by hand never ends it. The person quits SkyCtl from the tray
; (which refuses while it is busy); the app's own updater stops it first, after the same check.
!macro SKYCTL_REFUSE_WHILE_RUNNING
  nsis_tauri_utils::FindProcess "skyctl-server.exe"
  Pop $R0
  ${If} $R0 = 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "The SkyCtl server is running (it may be recording). Quit SkyCtl from its tray icon, then run this again." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro SKYCTL_REFUSE_WHILE_RUNNING
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro SKYCTL_REFUSE_WHILE_RUNNING
!macroend
