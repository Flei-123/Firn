# SPDX-License-Identifier: MPL-2.0
# The installer writes the user environment of the PC, which belongs to somebody else: save it before and put it back
# after. Dot-source for the functions; with -WaitFor it is the guard that cleans up when the run is killed (heavy ends a
# job with `taskkill /T` as soon as the user is back, and then no `finally` block runs).
param([int]$WaitFor, [string]$Backup, [string]$Sandbox)

$UserVariables = "Path", "FIRN_HOME", "FIRNLIB"

function Save-UserEnvironment($file) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment")
    $saved = foreach ($name in $UserVariables) {
        if ($key.GetValueNames() -contains $name) {
            # Unexpanded and with its kind, or %VARIABLES% in the user's Path would be frozen.
            @{ name = $name; value = $key.GetValue($name, $null, "DoNotExpandEnvironmentNames"); kind = "$($key.GetValueKind($name))" }
        } else { @{ name = $name; value = $null; kind = $null } }
    }
    $key.Close()
    ConvertTo-Json @($saved) | Set-Content -Encoding UTF8 $file
}

# Restores once: the backup file is the marker that there is still something to do.
function Restore-Machine($backup, $sandbox) {
    if (Test-Path $backup) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
        foreach ($entry in (Get-Content -Raw -Encoding UTF8 $backup | ConvertFrom-Json)) {
            if ($null -eq $entry.kind) { $key.DeleteValue($entry.name, $false) }
            else { $key.SetValue($entry.name, $entry.value, [Microsoft.Win32.RegistryValueKind]$entry.kind) }
        }
        $key.Close()
        # Only this call tells running programs (Explorer) that the environment changed.
        [Environment]::SetEnvironmentVariable("FIRN_NEWCOMER_REFRESH", $null, "User")
        Remove-Item -Force $backup
    }
    if (Test-Path $sandbox) { Remove-Item -Recurse -Force $sandbox -ErrorAction SilentlyContinue }
}

if ($WaitFor) {
    Wait-Process -Id $WaitFor -ErrorAction SilentlyContinue
    Restore-Machine $Backup $Sandbox
}
