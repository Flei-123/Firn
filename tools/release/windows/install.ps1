param(
    [string]$Url = "https://playground.fleitec.com/firn",
    [string]$Channel = "nightly",
    [string]$Destination = (Join-Path $env:LOCALAPPDATA "firn"),
    [switch]$SkipExtension
)
$Platform = "windows-x86_64"
$DefaultDestination = Join-Path $env:LOCALAPPDATA "firn"

function Add-ToUserPath($directory) {
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    # @(..) keeps a list: with one entry PowerShell would answer a string and "+" would glue the two paths.
    $entries = @("$current" -split ";" | Where-Object { $_ })
    if ($entries -notcontains $directory) {
        [Environment]::SetEnvironmentVariable("Path", (($entries + $directory) -join ";"), "User")
        Write-Output "added to PATH: $directory"
    }
    if (($env:Path -split ";") -notcontains $directory) { $env:Path = "$env:Path;$directory" }
}

function Get-Release($base, $channel) {
    $manifest = Invoke-RestMethod -UseBasicParsing "$base/$channel/manifest.json"
    $entry = $manifest.platforms.$Platform
    if (-not $entry) { throw "release $($manifest.version) has no build for $Platform" }
    return @{ Version = $manifest.version; File = $entry.file; Sha256 = $entry.sha256 }
}

function Expand-Release($base, $channel) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $release = Get-Release $base $channel
    $work = Join-Path ([IO.Path]::GetTempPath()) ("firn-install-" + [Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory $work | Out-Null
    $zip = Join-Path $work $release.File
    Invoke-WebRequest -UseBasicParsing "$base/$channel/$($release.File)" -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower() -ne $release.Sha256) { throw "SHA-256 mismatch for $($release.File)" }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, (Join-Path $work "x"))
    return (Get-ChildItem (Join-Path $work "x") -Directory | Select-Object -First 1).FullName
}

function Invoke-Tool($tool, $arguments) {
    & $tool @arguments
    if ($LASTEXITCODE -ne 0) { throw "firn $($arguments -join ' ') failed with exit code $LASTEXITCODE" }
}

# A function, so that `irm ... | iex` does not change the preference variables of the caller's session.
function Install-Firn($Source) {
    $ErrorActionPreference = "Stop"
    $ProgressPreference = "SilentlyContinue"
    $Cleanup = $null
    if (-not $Source -or -not (Test-Path (Join-Path $Source "bin\firn.exe"))) {
        Write-Output "downloading firn from $Url ($Channel)"
        $Source = Expand-Release $Url $Channel
        $Cleanup = Split-Path $Source -Parent
    }

    try {
        Write-Output "installing firn to $Destination"
        New-Item -ItemType Directory -Force $Destination | Out-Null
        $env:FIRN_HOME = $Destination
        if ($Destination -ne $DefaultDestination) { [Environment]::SetEnvironmentVariable("FIRN_HOME", $Destination, "User") }
        $tool = Join-Path $Source "bin\firn.exe"
        Invoke-Tool $tool @("channel", $Url, $Channel)
        Invoke-Tool $tool @("install", "--channel", $Channel)
        Add-ToUserPath (Join-Path $Destination "bin")
        if ([Environment]::GetEnvironmentVariable("FIRNLIB", "User")) {
            [Environment]::SetEnvironmentVariable("FIRNLIB", $null, "User")
            Remove-Item Env:FIRNLIB -ErrorAction SilentlyContinue
            Write-Output "removed the old user variable FIRNLIB (every version carries its own lib)"
        }
        if (-not $SkipExtension) {
            $extension = Get-ChildItem (Join-Path $Source "vscode-firn-*.vsix") -ErrorAction SilentlyContinue | Select-Object -First 1
            $editors = "code", "code-insiders", "codium" | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue }
            if ($extension) {
                # The download folder is deleted below: keep the extension for a VS Code installed later.
                $kept = Join-Path $Destination "vscode-firn.vsix"
                Copy-Item -Force $extension.FullName $kept
                if (-not $editors) { Write-Output "VS Code not found on PATH. Install later: code --install-extension `"$kept`"" }
                foreach ($editor in $editors) { & $editor --install-extension $kept --force }
            }
        }
        Invoke-Tool (Join-Path $Destination "bin\firn.exe") @("version")
        Write-Output "done. Open a NEW terminal, then: firn version ; firn update ; firn new hello ; cd hello ; firn run"
    } finally {
        if ($Cleanup) { Remove-Item -Recurse -Force $Cleanup -ErrorAction SilentlyContinue }
    }
}

Install-Firn $PSScriptRoot
