# SPDX-License-Identifier: MPL-2.0
# The stranger's path on a Windows PC, started by ../newcomer.sh in a folder that holds this script, steps.tsv and either
# pub\ (a local channel) or install-line.txt (the command of the README, against the published channel).
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$BudgetSeconds = 300
$WindowTimeoutSeconds = 60
$here = $PSScriptRoot
. "$here\user_environment.ps1"
$script:passed = 0
$script:failed = 0
# What every Windows terminal has on its Path, no matter what is installed.
$SystemPath = "$env:SystemRoot\System32;$env:SystemRoot;$env:SystemRoot\System32\WindowsPowerShell\v1.0"

function Test-Step($name, [scriptblock]$body) {
    try {
        $null = & $body
        $script:passed++
        Write-Output "ok   $name"
    } catch {
        $script:failed++
        Write-Output "FAIL $name"
        Write-Output "     $_"
    }
}

# An empty home and a PATH with nothing but Windows itself: no compiler, no editor, no earlier firn of this PC.
function Enter-EmptyHome($sandbox) {
    foreach ($name in "home", "home\Local", "home\Roaming", "temp", "work") {
        New-Item -ItemType Directory -Force (Join-Path $sandbox $name) | Out-Null
    }
    $env:USERPROFILE = "$sandbox\home"
    $env:HOME = "$sandbox\home"
    $env:LOCALAPPDATA = "$sandbox\home\Local"
    $env:APPDATA = "$sandbox\home\Roaming"
    $env:TEMP = "$sandbox\temp"
    $env:TMP = "$sandbox\temp"
    Remove-Item Env:FIRN_HOME, Env:FIRNLIB -ErrorAction SilentlyContinue
    $env:Path = $SystemPath
}

# In a console of its own, as the stranger types it: `iex` would otherwise share the variables of this script.
function Install-AsStranger {
    $line = Join-Path $here "install-line.txt"
    if (Test-Path $line) {
        $how = @("-Command", (Get-Content -Raw $line).Trim())
    } else {
        $url = "file:///" + (Join-Path $here "pub").Replace("\", "/")
        $how = @("-File", (Join-Path $here "pub\install.ps1"), "-Url", $url)
    }
    $output = powershell.exe -NoProfile -ExecutionPolicy Bypass @how
    if ($LASTEXITCODE -ne 0) { throw "installer (exit $LASTEXITCODE): $(($output | Select-Object -Last 5) -join ' | ')" }
}

# What a terminal opened after the installation gets: Windows plus what the installer added to the user Path.
function Get-AddedPathEntries($before) {
    $after = [Environment]::GetEnvironmentVariable("Path", "User") -split ";"
    return @($after | Where-Object { $_ -and (($before -split ";") -notcontains $_) })
}

function Invoke-Terminal($folder, $command) {
    Set-Location (Join-Path $work $folder)
    $output = cmd.exe /d /c "$command 2>&1"
    if ($LASTEXITCODE -ne 0) { throw "$command (exit $LASTEXITCODE): $(($output | Select-Object -Last 5) -join ' | ')" }
}

function Test-WebServer {
    $listener = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $port = $listener.LocalEndpoint.Port
    $listener.Stop()
    $server = Start-Process "$work\api\api.exe" -ArgumentList $port -WorkingDirectory "$work\api" -WindowStyle Hidden -PassThru
    try {
        foreach ($attempt in 1..50) {
            try {
                $answer = (Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$port/hello/firn" -TimeoutSec 2).Content
                if ("$answer".Trim() -ne "hello firn") { throw "unexpected answer: $answer" }
                return
            } catch [Net.WebException] { Start-Sleep -Milliseconds 200 }
        }
        throw "no answer on port $port"
    } finally { Stop-Process -InputObject $server -Force; $server.WaitForExit() }
}

function Test-Window {
    $app = Start-Process "$work\win\win.exe" -WorkingDirectory "$work\win" -PassThru
    try {
        $end = (Get-Date).AddSeconds($WindowTimeoutSeconds)
        while ((Get-Date) -lt $end -and -not $app.HasExited) {
            $app.Refresh()
            if ($app.MainWindowTitle -eq "win") { return }
            Start-Sleep -Milliseconds 100
        }
        throw "no window titled 'win'"
    } finally { if (-not $app.HasExited) { Stop-Process -InputObject $app -Force; $app.WaitForExit() } }
}

$sandbox = Join-Path ([IO.Path]::GetTempPath()) ("firn-newcomer-" + [Guid]::NewGuid().ToString("N"))
$backup = "$sandbox.environment.json"
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
Save-UserEnvironment $backup
# Through WMI, so the guard is no child of this job and survives its `taskkill /T`.
$guard = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$here\user_environment.ps1`" -WaitFor $PID -Backup `"$backup`" -Sandbox `"$sandbox`""
$started = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $guard }
if ($started.ReturnValue -ne 0) {
    Remove-Item -Force $backup
    throw "cannot start the cleanup guard (WMI code $($started.ReturnValue)), nothing was installed"
}
try {
    Enter-EmptyHome $sandbox
    $work = "$sandbox\work"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Test-Step "install with the README command" { Install-AsStranger }
    $added = Get-AddedPathEntries $userPath
    $env:Path = "$SystemPath;" + ($added -join ";")
    foreach ($row in (Get-Content (Join-Path $here "steps.tsv"))) {
        $name, $folder, $command = $row -split "`t"
        Test-Step $name { Invoke-Terminal $folder $command.Replace("{exe}", ".exe") }
    }
    Test-Step "web-api: answers a request" { Test-WebServer }
    Test-Step "desktop-app: opens its window" { Test-Window }
    $elapsed = [int]$clock.Elapsed.TotalSeconds
    Test-Step "running apps after ${elapsed}s (limit ${BudgetSeconds}s)" { if ($elapsed -gt $BudgetSeconds) { throw "too slow" } }
    Test-Step "uninstall takes the PATH entry back" {
        Invoke-Terminal "." "firn uninstall --yes"
        $left = Get-AddedPathEntries $userPath
        if ($left.Count) { throw "still on the user Path: $left" }
    }
} finally {
    Set-Location $here
    # `firn uninstall` deletes its own folder a moment after it has ended.
    Start-Sleep -Seconds 3
    Restore-Machine $backup $sandbox
    Remove-Item -Recurse -Force (Join-Path $here "pub") -ErrorAction SilentlyContinue
}
Write-Output "newcomer windows: $script:passed ok, $script:failed errors"
exit ([int]($script:failed -gt 0))
