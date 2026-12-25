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

; Two of the makers' libraries need a Microsoft runtime that SkyCtl may not ship: Microsoft permits redistributing it only to licensed
; Visual Studio users. When it is missing, offer to open Microsoft's own download; the person runs it and accepts Microsoft's terms there
; (it asks for an administrator; SkyCtl itself does not). A silent or passive install (/S, the updater) asks nothing.
; The installer is a 32-bit program: $WINDIR\Sysnative is the real System32.
!macro SKYCTL_OFFER_RUNTIME PATTERN URL QUESTION
  ${IfNot} ${FileExists} "${PATTERN}"
    ${IfNot} ${Silent}
    ${AndIf} $PassiveMode <> 1
      MessageBox MB_YESNO|MB_ICONQUESTION "${QUESTION}" /SD IDNO IDNO +2
      ExecShell "open" "${URL}"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro SKYCTL_OFFER_RUNTIME "$WINDIR\WinSxS\amd64_microsoft.vc90.crt_*" "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe" "Only for a ZWO filter wheel (EFW) or rotator (CAA): Microsoft's Visual C++ 2008 Redistributable (x64) is not installed, and SkyCtl may not include it.$\r$\n$\r$\nOpen Microsoft's download now? You run it yourself and accept Microsoft's terms; it asks for an administrator. Microsoft no longer supports this 2008 runtime."
  !insertmacro SKYCTL_OFFER_RUNTIME "$WINDIR\Sysnative\vcomp140.dll" "https://aka.ms/vc14/vc_redist.x64.exe" "Only for an SVBONY camera: Microsoft's Visual C++ Redistributable (x64, 2015 or later) is not installed, and SkyCtl may not include it.$\r$\n$\r$\nOpen Microsoft's download now? You run it yourself and accept Microsoft's terms; it asks for an administrator."
!macroend
