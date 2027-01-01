# SPDX-License-Identifier: MPL-2.0
# One line per run and spot: frames per second, frame time percentiles and what was drawn (compare only equal vis/tris).
param([string]$Out = 'C:\mchz\out', [string]$Match = '*')
$inv = [Globalization.CultureInfo]::InvariantCulture
foreach ($csv in Get-ChildItem $Out -Filter "$Match.csv" | Sort-Object Name) {
  # the first frames of a recording are incomplete
  $ms = @(Import-Csv $csv.FullName | Select-Object -Skip 5 | % { [double]::Parse($_.MsBetweenPresents, $inv) }) | Sort-Object
  if ($ms.Count -lt 100) { "$($csv.BaseName) too few frames"; continue }
  $sum = ($ms | Measure-Object -Sum).Sum
  $tail = $ms[($ms.Count - [int]($ms.Count / 100))..($ms.Count - 1)]
  $low = 1000 / ($tail | Measure-Object -Average).Average
  $run, $spot = $csv.BaseName -split '_(?=[a-z]+$)'
  $seen = Select-String -Path "$Out\$run.log" -Pattern "SPOT $spot (vis=\S+ tris=\S+)" | % { $_.Matches[0].Groups[1].Value }
  "{0,-32} fps={1,5:N0} p50={2:N3} p95={3:N3} p99={4:N3} low1={5:N0} {6}" -f $csv.BaseName, (1000 * $ms.Count / $sum), $ms[[int]($ms.Count * 0.5)], $ms[[int]($ms.Count * 0.95)], $ms[[int]($ms.Count * 0.99)], $low, $seen
}
