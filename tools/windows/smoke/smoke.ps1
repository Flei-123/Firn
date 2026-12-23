# Smoke test of an installed Firn toolchain on a real Windows machine.
# Everything it creates lives under one scratch folder that is removed again.
param(
    [string]$Firn = "firn",
    [string]$Programs = $PSScriptRoot,
    [string]$Work = (Join-Path $env:TEMP "firn-smoke-$PID")
)

# Native tools write progress to stderr; "Stop" would turn that into a failure.
$ErrorActionPreference = "Continue"
$script:failed = 0

function Invoke-Firn([string[]]$Arguments) {
    $output = & $Firn @Arguments 2>&1 | Out-String
    return @{ Code = $LASTEXITCODE; Output = $output.Trim() }
}

function Assert-Firn($Name, [string[]]$Arguments, [int]$ExpectedExit = 0, $Match = "") {
    $result = Invoke-Firn $Arguments
    if ($result.Code -eq $ExpectedExit -and $result.Output -match $Match) {
        Write-Output "PASS $Name"
        return
    }
    $script:failed++
    Write-Output "FAIL $Name (exit $($result.Code), expected $ExpectedExit)"
    Write-Output $result.Output
}

function Test-ProjectCommands {
    Assert-Firn "version" @("version")
    Assert-Firn "doctor" @("doctor")
    Assert-Firn "new console" @("new", "app")
    Assert-Firn "run" @("run", "app") 0 "hi"
    Assert-Firn "test" @("test", "app")
    Assert-Firn "check" @("check", "app")
    Assert-Firn "fmt" @("fmt", "-c", "app\src\main.fi")
    Assert-Firn "build" @("build", "app", "-o", "app.exe")
    Assert-Firn "eval" @("eval", "6 * 7") 0 "^42$"
    Assert-Firn "new web-api" @("new", "web-api", "shop")
    Assert-Firn "check web-api" @("check", "shop")
}

function Test-PathDependency {
    Assert-Firn "new lib" @("new", "geo", "--lib")
    Push-Location "app"
    Assert-Firn "add" @("add", "geo", "../geo")
    Assert-Firn "run with dependency" @("run") 0 "hi"
    Pop-Location
}

function Test-Programs {
    $list = Get-Content (Join-Path $Programs "programs.txt") | Where-Object { $_ -and $_ -notmatch "^#" }
    foreach ($entry in $list) {
        $source = Join-Path $Programs $entry
        $header = Get-Content $source -TotalCount 1
        if ($header -notmatch "expect_exit: (\d+)") {
            $script:failed++
            Write-Output "FAIL $entry (no expect_exit header)"
            continue
        }
        Assert-Firn $entry @("run", $source) ([int]$Matches[1])
    }
}

$Programs = (Resolve-Path $Programs).Path
New-Item -ItemType Directory -Force $Work | Out-Null
Push-Location $Work
try {
    Test-ProjectCommands
    Test-PathDependency
    Test-Programs
} finally {
    Pop-Location
    Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
}
Write-Output "smoke: $script:failed failure(s)"
exit ([int]($script:failed -gt 0))
