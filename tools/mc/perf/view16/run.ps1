# SPDX-License-Identifier: MPL-2.0
# One client run against the benchmark server: three viewpoints, a full turn at each, frame times by PresentMon.
# $Base\$Client\mcplay-bench.exe is the build under test; results go to $Base\out.
param([string]$Client, [string]$Gfx = 'gl', [int]$Radius = 16, [string]$Tag, [int]$Secs = 12,
  [string]$Base = 'C:\mchz', [string]$ServerHost, [int]$Port = 25611, [string]$RconPassword,
  [int]$MinColumns = 1021, [int]$WaitLimit = 240, [string]$Extra = '', [string]$Spots = 'spots.txt', [switch]$Shots)
$ErrorActionPreference = 'Stop'
$out = "$Base\out"; New-Item -ItemType Directory -Force $out | Out-Null
$id = "${Client}_${Gfx}_r${Radius}_$Tag"; $log = "$out\$id.log"; $clientLog = "$out\$id.out"
function L($m) { ("{0} {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) | Add-Content $log }
. "$PSScriptRoot\rcon.ps1"
. "$PSScriptRoot\window.ps1"
. "$PSScriptRoot\world.ps1"
Connect-Rcon $ServerHost ($Port + 100) $RconPassword
# same light and sky in every run, else screenshots of two builds cannot be compared
'gamerule doDaylightCycle false', 'gamerule doWeatherCycle false', 'time set 6000', 'weather clear' | % { Invoke-Rcon $_ | Out-Null }
$name = 'Bench'
$quit = "$out\quit_$id"; Remove-Item $quit -ErrorAction SilentlyContinue
$backend = if ($Gfx -eq 'vk') { 'set MCPLAY_GFX=vk' } else { 'set MCPLAY_GL=1' }
$env = @($backend, 'set MCPLAY_LOD=0', 'set MCPLAY_VSYNC=0', 'set MCPLAY_FPS=0', "set MCPLAY_VIEW=$Radius",
  'set MCPLAY_W=1600', 'set MCPLAY_H=900', 'set MCPLAY_AUDIO=0', 'set MCPLAY_PROGRESS=1', "set MC_VANILLA_JAR=$Base\client-1.20.1.jar",
  "set MC_VANILLA_CACHE=$Base\cache", "set MCPLAY_QUIT_FILE=$quit", 'set MCPLAY_RUN_S=900') + ($Extra -split ';')
$cmdFile = "$Base\run_$Client.cmd"
(@('@echo off', "cd /d $Base\$Client") + $env + "mcplay-bench.exe $ServerHost $Port $name > $clientLog 2>&1") | Set-Content $cmdFile -Encoding ASCII

$proc = Start-ClientTask $cmdFile 'mcplay-bench'
if (-not $proc) { L 'client did not start'; exit 2 }
for ($i = 0; $i -lt 240; $i++) { if ((Invoke-Rcon 'list') -match $name) { break }; if ($proc.HasExited) { L 'client exited before joining'; exit 3 }; Start-Sleep -Milliseconds 500 }
if ((Invoke-Rcon 'list') -notmatch $name) { L 'never joined'; Stop-Process -Id $proc.Id -Force; exit 4 }
$window = Show-ClientWindow $proc
L "pid $($proc.Id) joined, window $($window.Width)x$($window.Height)"

$inv = [Globalization.CultureInfo]::InvariantCulture
$status = 0
foreach ($spot in (Get-Content "$PSScriptRoot\$Spots")) {
  $sn, $x, $y, $z = $spot.Split(' ')
  $before = (Get-Progress $clientLog).chunks
  Invoke-Rcon "tp $name $x $y $z 0 15" | Out-Null
  if (-not (Wait-World $clientLog $before $MinColumns $WaitLimit)) { L "INVALID $sn world incomplete after $WaitLimit s"; $status = 5; continue }
  if ($Shots) { Save-WindowShot $window "$out\${id}_$sn.png" }
  $csv = "$out\${id}_$sn.csv"; Remove-Item $csv -ErrorAction SilentlyContinue
  $pm = Start-Process "$Base\PresentMon.exe" -ArgumentList '--process_id', $proc.Id, '--output_file', $csv, '--timed', $Secs, '--terminate_after_timed', '--no_console_stats', '--stop_existing_session' -PassThru -WindowStyle Hidden
  $sw = [Diagnostics.Stopwatch]::StartNew(); $steps = $Secs * 20; $seen = @()
  for ($k = 0; $k -lt $steps; $k++) {
    Invoke-Rcon ("tp $name $x $y $z {0} 15" -f (-180 + 360.0 * $k / $steps).ToString('0.0', $inv)) | Out-Null
    if ($k % 20 -eq 10) { $seen += , (Get-Progress $clientLog) }
    $wait = ($k + 1) * 50 - $sw.ElapsedMilliseconds; if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
  }
  $pm.WaitForExit(20000) | Out-Null
  $vis = ($seen | % { $_.vis } | Measure-Object -Average).Average
  $tris = ($seen | % { $_.tris } | Measure-Object -Average).Average
  L ("SPOT $sn vis={0:N0} tris={1:N0} ws_mb={2} gpu={3}" -f $vis, $tris, [int]((Get-Process -Id $proc.Id).WorkingSet64 / 1MB), ((nvidia-smi --query-gpu=utilization.gpu,memory.used --format=csv,noheader) -join ' '))
}
Set-Content $quit 'q'
if (-not $proc.WaitForExit(15000)) { Stop-Process -Id $proc.Id -Force }
Close-Rcon
Stop-ClientTask
L 'END'
exit $status
