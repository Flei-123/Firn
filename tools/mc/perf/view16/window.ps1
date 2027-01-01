# SPDX-License-Identifier: MPL-2.0
# Starting the client in the logged-in user's session, placing its window, screenshots.
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W32 {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref PT p);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[W32]::SetProcessDPIAware() | Out-Null
Add-Type -AssemblyName System.Drawing

# The game must run as the logged-in user, not as SYSTEM, else it gets no desktop.
function Start-ClientTask([string]$cmdFile, [string]$processName) {
  $user = (Get-CimInstance Win32_ComputerSystem).UserName
  $act = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c $cmdFile"
  $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
  $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -Priority 4
  Register-ScheduledTask -TaskName 'mc_view16' -Action $act -Principal $principal -Settings $set -Force | Out-Null
  $t0 = Get-Date; Start-ScheduledTask -TaskName 'mc_view16'
  for ($i = 0; $i -lt 60; $i++) {
    Start-Sleep -Milliseconds 500
    $p = Get-Process $processName -ErrorAction SilentlyContinue | ? { $_.StartTime -ge $t0.AddSeconds(-2) } | Select-Object -First 1
    if ($p) { return $p }
  }
}
function Stop-ClientTask { Unregister-ScheduledTask -TaskName 'mc_view16' -Confirm:$false }

function Show-ClientWindow($proc) {
  $proc.Refresh(); $hwnd = $proc.MainWindowHandle
  for ($i = 0; $i -lt 20 -and $hwnd -eq [IntPtr]::Zero; $i++) { Start-Sleep 1; $proc.Refresh(); $hwnd = $proc.MainWindowHandle }
  [W32]::SetWindowPos($hwnd, [IntPtr](-1), 40, 40, 0, 0, 0x0041) | Out-Null; [W32]::SetForegroundWindow($hwnd) | Out-Null
  $r = New-Object W32+RECT; [W32]::GetClientRect($hwnd, [ref]$r) | Out-Null
  return @{ Handle = $hwnd; Width = $r.R; Height = $r.B }
}
function Save-WindowShot($window, [string]$path) {
  $p = New-Object W32+PT; [W32]::ClientToScreen($window.Handle, [ref]$p) | Out-Null
  $bmp = New-Object Drawing.Bitmap($window.Width, $window.Height); $gr = [Drawing.Graphics]::FromImage($bmp)
  $gr.CopyFromScreen($p.X, $p.Y, 0, 0, $bmp.Size)
  $bmp.Save($path); $gr.Dispose(); $bmp.Dispose()
}
