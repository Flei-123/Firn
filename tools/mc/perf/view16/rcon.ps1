# SPDX-License-Identifier: MPL-2.0
# Minimal RCON client for the benchmark server.
function Send-RconPacket([int]$type, [string]$body) {
  $b = [Text.Encoding]::UTF8.GetBytes($body); $ms = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter($ms)
  $w.Write([int](10 + $b.Length)); $w.Write([int]7); $w.Write([int]$type); $w.Write($b); $w.Write([byte]0); $w.Write([byte]0); $w.Flush()
  $buf = $ms.ToArray(); $script:rconStream.Write($buf, 0, $buf.Length)
  $head = New-Object byte[] 4; $n = 0; while ($n -lt 4) { $n += $script:rconStream.Read($head, $n, 4 - $n) }
  $len = [BitConverter]::ToInt32($head, 0); $r = New-Object byte[] $len
  $n = 0; while ($n -lt $len) { $n += $script:rconStream.Read($r, $n, $len - $n) }
  return [Text.Encoding]::UTF8.GetString($r, 8, [Math]::Max(0, $len - 10))
}
function Connect-Rcon([string]$serverHost, [int]$port, [string]$password) {
  $script:rconClient = New-Object Net.Sockets.TcpClient($serverHost, $port)
  $script:rconClient.NoDelay = $true
  $script:rconStream = $script:rconClient.GetStream()
  Send-RconPacket 3 $password | Out-Null
}
function Invoke-Rcon([string]$command) { Send-RconPacket 2 $command }
function Close-Rcon { $script:rconClient.Close() }
