#Requires -Version 7.5
param([Parameter(Mandatory)][string]$OpenCodeExe)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$name = 'OpenCodeQuotaTileLocal-' + $identity.User.Value
if (Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue) {
    throw 'Local refresh task already exists. Review or remove it before reinstalling.'
}
$reader = Join-Path $PSScriptRoot 'read-local-quota.ps1'
$launcher = Join-Path $PSScriptRoot 'run-local-refresh.vbs'
$pwsh = Join-Path $PSHOME 'pwsh.exe'
$wscript = Join-Path ([Environment]::SystemDirectory) 'wscript.exe'
foreach ($path in @($OpenCodeExe, $reader, $launcher, $pwsh, $wscript)) {
    # WScript Shell.Run expands percent-delimited environment variables.
    if (-not [IO.Path]::IsPathFullyQualified($path) -or $path.Contains('%') -or -not [IO.File]::Exists($path)) {
        throw 'All launcher paths must be existing absolute paths without percent signs.'
    }
}
$OpenCodeExe = [IO.Path]::GetFullPath($OpenCodeExe)
& $pwsh -NoProfile -NonInteractive -File $reader -OpenCodeExe $OpenCodeExe -UpdateFeed
if ($LASTEXITCODE -ne 0) { throw 'Local quota preflight failed. The selected feed was not changed.' }

$arguments = '//B //NoLogo "{0}" "{1}" "{2}" "{3}"' -f $launcher, $pwsh, $reader, $OpenCodeExe
$action = New-ScheduledTaskAction -Execute $wscript -Argument $arguments
# No repetition duration means the one-minute repetition does not expire.
$repeat = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 1)
$logon = New-ScheduledTaskTrigger -AtLogOn -User $identity.Name
$principal = New-ScheduledTaskPrincipal -UserId $identity.Name -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -StartWhenAvailable `
    -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName $name -Action $action -Trigger @($repeat, $logon) -Principal $principal -Settings $settings | Out-Null
try {
    [IO.File]::WriteAllText((Join-Path $env:LOCALAPPDATA 'OpenCodeQuotaTileFeed/local.enabled'), '')
} catch {
    Unregister-ScheduledTask -TaskName $name -Confirm:$false
    throw
}
Write-Output "Enabled local quota refresh: $name"
