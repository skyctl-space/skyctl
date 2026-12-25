# Sends Ctrl+C to the console of the process in $env:STOP_PID, the way the Windows app stops its server (windows/shell/src/server.rs).
# For scripts/windows-app-check.sh.
$ErrorActionPreference = 'Stop'
Add-Type -Namespace Win32 -Name Console -MemberDefinition @'
[DllImport("kernel32.dll", SetLastError=true)] public static extern bool FreeConsole();
[DllImport("kernel32.dll", SetLastError=true)] public static extern bool AttachConsole(uint pid);
[DllImport("kernel32.dll", SetLastError=true)] public static extern bool SetConsoleCtrlHandler(System.IntPtr handler, bool add);
[DllImport("kernel32.dll", SetLastError=true)] public static extern bool GenerateConsoleCtrlEvent(uint ctrlEvent, uint group);
'@
[void][Win32.Console]::FreeConsole()
if (-not [Win32.Console]::AttachConsole([uint32]$env:STOP_PID)) { exit 1 }
[void][Win32.Console]::SetConsoleCtrlHandler([System.IntPtr]::Zero, $true)
$sent = [Win32.Console]::GenerateConsoleCtrlEvent(0, 0)
Start-Sleep -Milliseconds 500
[void][Win32.Console]::FreeConsole()
if (-not $sent) { exit 1 }
exit 0
