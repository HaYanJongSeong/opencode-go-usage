#Requires -Version 7.5
$ErrorActionPreference = 'Stop'
$tile = Split-Path -Parent $PSScriptRoot
$reader = Join-Path $tile 'read-local-quota.ps1'
$pwsh = Join-Path $PSHOME 'pwsh.exe'
$fake = Join-Path $PSScriptRoot 'bin/Release/net9.0-windows/TileContent.Tests.exe'
& dotnet build (Join-Path $PSScriptRoot 'TileContent.Tests.csproj') -c Release --nologo
if ($LASTEXITCODE -ne 0) { throw 'Fixture build failed.' }
$tmp = Join-Path $env:TEMP ('quota reader ' + [guid]::NewGuid().ToString('N'))
$originalLocal = $env:LOCALAPPDATA
$originalConfig = $env:OPENCODE_CONFIG_CONTENT
$originalMode = $env:FAKE_QUOTA_MODE

function Invoke-Reader([int]$TimeoutSeconds = 10, [switch]$UpdateFeed) {
    $out = Join-Path $tmp 'out.txt'
    $err = Join-Path $tmp 'err.txt'
    $extra = @(if ($UpdateFeed) { '-UpdateFeed' })
    & $pwsh -NoLogo -NoProfile -NonInteractive -File $reader -OpenCodeExe $fake -TimeoutSeconds $TimeoutSeconds @extra > $out 2> $err
    return @{ Code = $LASTEXITCODE; Out = [IO.File]::ReadAllText($out); Err = [IO.File]::ReadAllText($err) }
}
function Assert([bool]$ok, [string]$message) { if (-not $ok) { throw "FAIL: $message" } }

try {
    [void][IO.Directory]::CreateDirectory($tmp)
    $env:LOCALAPPDATA = $tmp
    $env:OPENCODE_CONFIG_CONTENT = 'parent-config-must-not-change'
    $env:FAKE_QUOTA_MODE = 'ok'
    $r = Invoke-Reader
    Assert ($r.Code -eq 0) "RPC args/config or snapshot rejected ($($r.Code))."
    $j = $r.Out | ConvertFrom-Json
    Assert ($j.go.windows.Count -eq 3 -and $j.go.windows[0].remainingPercent -eq 93.9) 'Go windows lost.'
    Assert ($j.go.windows[1].remainingPercent -eq 0 -and $null -eq $j.go.windows[1].resetsAt) 'Go zero or null reset lost.'
    Assert (($j.PSObject.Properties.Name) -notcontains 'codex') 'Codex section should not be emitted.'
    Assert (($r.Out + $r.Err) -notmatch 'SECRET|token|label') 'Raw fields or stderr leaked.'
    Assert ($env:OPENCODE_CONFIG_CONTENT -eq 'parent-config-must-not-change') 'Parent config changed.'

    $feed = Join-Path $tmp 'OpenCodeQuotaTileFeed'
    $local = Join-Path $feed 'local-quota.json'
    $remote = Join-Path $feed 'quota.json'
    [IO.File]::WriteAllText($remote, 'remote fixture')
    $r = Invoke-Reader -UpdateFeed
    Assert ($r.Code -eq 0 -and -not ($r.Out + $r.Err).Trim()) "Feed update failed or was not silent. Exit=$($r.Code) stdout chars=$($r.Out.Length) stderr chars=$($r.Err.Length)"
    $saved = [IO.File]::ReadAllText($local)
    Assert (([IO.File]::ReadAllText($remote)) -ceq 'remote fixture') 'Local update changed the shared feed.'
    Assert (-not [IO.File]::Exists((Join-Path $feed 'local.enabled'))) 'Reader opted in without installer.'
    foreach ($mode in 'fail', 'bad', 'bare', 'stale', 'missing', 'badreset', 'transient', 'large', 'timeout') {
        $env:FAKE_QUOTA_MODE = $mode
        $r = Invoke-Reader -TimeoutSeconds 2 -UpdateFeed
        Assert ($r.Code -ne 0 -and -not ($r.Out + $r.Err).Trim()) "Failure mode $mode succeeded or emitted output."
        Assert (([IO.File]::ReadAllText($local)) -ceq $saved) "Failure mode $mode rewrote last good snapshot."
    }
    $env:FAKE_QUOTA_MODE = 'ok'
    $lock = [IO.File]::Open((Join-Path $feed 'local-refresh.lock'), 'Open', 'ReadWrite', 'None')
    try { Assert ((Invoke-Reader -UpdateFeed).Code -eq 5) 'Concurrent refresh not rejected.' }
    finally { $lock.Dispose() }
    $env:FAKE_QUOTA_MODE = 'expired'
    $r = Invoke-Reader
    Assert ($r.Code -eq 0 -and ($r.Out | ConvertFrom-Json).go.error.code -eq 'expired') 'Definitive expiration lost.'
}
finally {
    $env:LOCALAPPDATA = $originalLocal
    $env:OPENCODE_CONFIG_CONTENT = $originalConfig
    $env:FAKE_QUOTA_MODE = $originalMode
    if ([IO.Directory]::Exists($tmp)) { Remove-Item -LiteralPath $tmp -Recurse -Force }
}
Write-Output 'PASS: standalone RPC, sanitized snapshot, timeout, exclusive refresh, and isolated last-good feed.'
