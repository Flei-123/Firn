# SPDX-License-Identifier: MPL-2.0
# Waiting until the client has the whole view. A fixed settle time is not enough: a busy or freshly generating server
# delivers columns late, and the run then measures only a part of the geometry.

# The last "mcplay: progress" line of the client log as a table of numbers.
function Get-Progress([string]$clientLog) {
  $state = @{ chunks = 0; ssec = 0; vis = 0; tris = 0; pend = -1; infl = -1 }
  $line = Get-Content $clientLog -Tail 40 -ErrorAction SilentlyContinue | Select-String 'mcplay: progress' | Select-Object -Last 1
  if ($line) { foreach ($m in [regex]::Matches($line.Line, '(\w+)=(\d+)')) { $state[$m.Groups[1].Value] = [long]$m.Groups[2].Value } }
  return $state
}

# Complete = every column of the view arrived since the teleport, all are in the stream (24 sections each) and the
# mesher is idle; three samples in a row. The spots are far apart, so all columns are new at each spot.
# `pend` does not reach 0: sections of the columns just outside the view radius stay listed, it only has to hold still.
function Wait-World([string]$clientLog, [long]$chunksBefore, [int]$minColumns, [int]$limitSeconds) {
  $deadline = (Get-Date).AddSeconds($limitSeconds); $stable = 0; $lastPend = -1
  while ((Get-Date) -lt $deadline) {
    Start-Sleep 2
    $p = Get-Progress $clientLog
    $done = $p.chunks - $chunksBefore -ge $minColumns -and $p.ssec -ge $minColumns * 24 -and $p.pend -eq $lastPend -and $p.infl -eq 0
    $lastPend = $p.pend
    if ($done) { $stable++ } else { $stable = 0 }
    if ($stable -ge 3) { return $true }
  }
  return $false
}
