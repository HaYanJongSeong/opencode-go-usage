# Requires an OpenCode v2 CLI authenticated on this PC with the go-codex-usage plugin loaded.
# Reads only through the official local RPC; never reads tokens, cookies or databases.
param(
    [string]$RpcPath = '/api/rpc/go-codex-quota/read'
)

$ErrorActionPreference = 'Stop'
$allowed = @('auth', 'origin', 'unauthorized', 'rate_limit', 'http', 'network', 'timeout', 'cancelled', 'size', 'json', 'schema', 'expired')

function Fail([int]$code, [string]$message) {
    [Console]::Error.WriteLine($message)
    exit $code
}

$command = Get-Command opencode -ErrorAction SilentlyContinue
if (-not $command) { Fail 2 'OpenCode CLI is not available on this PC.' }

$raw = & $command.Source api post $RpcPath --data '{"input":{}}' 2>$null
if ($LASTEXITCODE -ne 0) { Fail 3 'Local quota RPC is unavailable.' }
$text = (@($raw) -join "`n").Trim()
if ($text.Length -eq 0) { Fail 4 'Local quota RPC returned no data.' }

try { $snapshot = $text | ConvertFrom-Json -Depth 12 } catch { Fail 4 'Local quota RPC returned invalid data.' }

$stamp = $snapshot.checkedAt
if ($null -eq $stamp) { Fail 4 'Local quota RPC returned no observation time.' }
try {
    if ($stamp -is [DateTimeOffset]) { $checked = $stamp.ToUniversalTime() }
    elseif ($stamp -is [DateTime]) {
        $checked = [DateTimeOffset]::new([DateTime]::SpecifyKind($stamp, [DateTimeKind]::Utc)).ToUniversalTime()
    }
    else {
        if ([string]$stamp -notmatch '^\d{4}-\d{2}-\d{2}T.*(Z|[+-]\d{2}:\d{2})$') { throw 'Bad timestamp.' }
        $checked = [DateTimeOffset]::Parse([string]$stamp, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal)
    }
} catch { Fail 4 'Local quota RPC returned an invalid observation time.' }
if ($checked -gt [DateTimeOffset]::UtcNow.AddMinutes(5)) { Fail 4 'Local quota RPC observation time is in the future.' }

function Convert-Section($section) {
    if ($null -eq $section -or $section -isnot [pscustomobject]) { throw 'Bad section.' }
    if ($section.PSObject.Properties.Name -contains 'error') {
        $code = [string]$section.error.code
        if ($code -notin $allowed) { $code = 'schema' }
        return @{ error = @{ code = $code } }
    }
    $windows = @()
    foreach ($window in @($section.windows)) {
        if ($null -eq $window) { continue }
        try { $value = [Convert]::ToDouble($window.remainingPercent, [Globalization.CultureInfo]::InvariantCulture) }
        catch { throw 'Bad remaining percent.' }
        if ($value -lt 0 -or $value -gt 100) { throw 'Out of range remaining percent.' }
        $reset = $window.resetsAt
        if ($null -eq $reset) { $resetOut = $null }
        elseif ($reset -is [DateTimeOffset]) { $resetOut = $reset.ToUniversalTime().ToString('o') }
        elseif ($reset -is [DateTime]) {
            $resetOut = [DateTimeOffset]::new([DateTime]::SpecifyKind($reset, [DateTimeKind]::Utc)).ToUniversalTime().ToString('o')
        }
        elseif ($reset -is [string]) { $resetOut = $reset }
        else { throw 'Bad reset time.' }
        $windows += @{ remainingPercent = $value; resetsAt = $resetOut }
    }
    if ($windows.Count -eq 0) { throw 'No usable windows.' }
    return @{ windows = $windows }
}

try {
    $go = Convert-Section $snapshot.go
    $codex = Convert-Section $snapshot.codex
} catch { Fail 4 'Local quota RPC returned an unsupported quota shape.' }

$result = [ordered]@{ checkedAt = $checked.ToUniversalTime().ToString('o'); go = $go; codex = $codex }
[Console]::Out.WriteLine(($result | ConvertTo-Json -Depth 8 -Compress))
exit 0
