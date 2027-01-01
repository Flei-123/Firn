# SPDX-License-Identifier: MPL-2.0
# A list of runs "client gfx radius tag", one after the other, only while nobody uses the PC.
param([string]$Runs, [string]$Base = 'C:\mchz', [string]$ServerHost, [string]$RconPassword, [string]$Extra = 'set MCPLAY_PROFILE=1', [string]$Spots = 'spots.txt', [int]$Secs = 12)
Add-Type @'
using System; using System.Runtime.InteropServices;
public class Idle {
  [StructLayout(LayoutKind.Sequential)] struct LII { public uint size; public uint time; }
  [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LII i);
  public static uint Seconds() { var i = new LII(); i.size = 8; GetLastInputInfo(ref i); return ((uint)Environment.TickCount - i.time) / 1000; }
}
'@
foreach ($run in ($Runs -split ',')) {
  $client, $gfx, $radius, $tag = $run.Trim().Split(' ')
  if ([Idle]::Seconds() -lt 120) { Add-Content "$Base\all.log" 'ABORT user is active'; break }
  if (Get-Process ffmpeg, blender -ErrorAction SilentlyContinue) { Add-Content "$Base\all.log" 'ABORT other render started'; break }
  Add-Content "$Base\all.log" "RUN $run $(Get-Date -Format HH:mm:ss)"
  powershell -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\run.ps1" -Client $client -Gfx $gfx -Radius $radius -Tag $tag -Base $Base -ServerHost $ServerHost -RconPassword $RconPassword -Extra $Extra -Spots $Spots -Secs $Secs
  Add-Content "$Base\all.log" "EXIT $run $LASTEXITCODE"
}
Add-Content "$Base\all.log" 'ALL-DONE'
