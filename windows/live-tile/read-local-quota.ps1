#Requires -Version 7.5
param(
    [Parameter(Mandatory)][string]$OpenCodeExe,
    [ValidateRange(1, 45)][int]$TimeoutSeconds = 30,
    [switch]$UpdateFeed
)

$ErrorActionPreference = 'Stop'
function Fail([int]$code, [string]$message) {
    # Scheduled runs report only an exit status; raw CLI output is never logged.
    if (-not $UpdateFeed) { [Console]::Error.WriteLine($message) }
    exit $code
}

if (-not [IO.Path]::IsPathFullyQualified($OpenCodeExe) -or
    [IO.Path]::GetExtension($OpenCodeExe) -ne '.exe' -or -not [IO.File]::Exists($OpenCodeExe)) {
    Fail 2 'Specify the absolute path to the OpenCode CLI executable.'
}

$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$feed = Join-Path $env:LOCALAPPDATA 'OpenCodeQuotaTileFeed'
$lock = $null
try {
    [void][IO.Directory]::CreateDirectory($feed)
    $lock = [IO.File]::Open((Join-Path $feed 'local-refresh.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
} catch { Fail 5 'Another local refresh is active or its lock is unavailable.' }

try {
    $start = [Diagnostics.ProcessStartInfo]::new($OpenCodeExe)
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.Environment['OPENCODE_CONFIG_CONTENT'] = ConvertTo-Json -Compress -InputObject @{
        plugins = @($root.Replace('\', '/'))
    }
    $body = ConvertTo-Json -Compress -InputObject @{ input = @{} }
    foreach ($arg in @('--standalone', 'api', 'post', '/api/rpc/go-codex-quota/read', '--data', $body)) {
        $start.ArgumentList.Add($arg)
    }

    try {
        $process = [Diagnostics.Process]::Start($start)
        $deadline = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds($TimeoutSeconds))
        $text = [Text.StringBuilder]::new()
        $buffer = [char[]]::new(4096)
        $stderr = $process.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null, $deadline.Token)
        while (($count = $process.StandardOutput.ReadAsync($buffer, 0, $buffer.Length).WaitAsync($deadline.Token).GetAwaiter().GetResult()) -gt 0) {
            if ($text.Length + $count -gt 65536) { throw 'Response too large.' }
            [void]$text.Append($buffer, 0, $count)
        }
        [void]$process.WaitForExitAsync($deadline.Token).GetAwaiter().GetResult()
        [void]$stderr.WaitAsync($deadline.Token).GetAwaiter().GetResult()
        if ($process.ExitCode -ne 0) { throw 'RPC unavailable.' }
    } catch { Fail 3 'Local quota RPC failed or timed out.' }
    finally {
        if ($process) {
            try { if (-not $process.HasExited) { $process.Kill($true); [void]$process.WaitForExit(2000) } } catch {}
            $process.Dispose()
        }
        if ($deadline) { $deadline.Dispose() }
    }

    function Convert-Time($value) {
        if ($value -isnot [string] -or $value -notmatch '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,7})?(Z|[+-]\d{2}:\d{2})$') { throw 'Bad timestamp.' }
        return [DateTimeOffset]::Parse($value, [Globalization.CultureInfo]::InvariantCulture).ToUniversalTime()
    }
    function Convert-Section($section) {
        if ($section -isnot [System.Collections.IDictionary]) { throw 'Bad section.' }
        if ($section.Contains('error')) {
            if ($section.error.code -ceq 'expired') { return @{ error = @{ code = 'expired' } } }
            throw 'Quota unavailable.'
        }
        if ($section.windows -isnot [array] -or $section.windows.Count -eq 0) { throw 'No windows.' }
        $windows = @(foreach ($window in $section.windows) {
            $value = $window.remainingPercent
            if (($value -isnot [long] -and $value -isnot [double]) -or
                -not [double]::IsFinite($value) -or $value -lt 0 -or $value -gt 100) { throw 'Bad percent.' }
            $reset = if ($null -ne $window.resetsAt) { (Convert-Time $window.resetsAt).ToString('o') }
            @{ remainingPercent = $value; resetsAt = $reset }
        })
        return @{ windows = $windows }
    }

    try {
        $snapshot = ($text.ToString() | ConvertFrom-Json -AsHashtable -DateKind String -Depth 12).output
        $checked = Convert-Time $snapshot.checkedAt
        $now = [DateTimeOffset]::UtcNow
        if ($checked -gt $now -or $checked -le $now.AddMinutes(-2)) { throw 'Observation is not current.' }
        $result = ConvertTo-Json -Depth 8 -Compress -InputObject ([ordered]@{
            checkedAt = $checked.ToString('o')
            go = Convert-Section $snapshot.go
            codex = Convert-Section $snapshot.codex
        })
        if ([Text.Encoding]::UTF8.GetByteCount($result) -gt 16384) { throw 'Snapshot too large.' }
    } catch { Fail 4 'Local quota RPC returned no usable current snapshot.' }

    if (-not $UpdateFeed) { [Console]::Out.WriteLine($result); exit 0 }
    $pending = Join-Path $feed ('local-quota.' + [guid]::NewGuid().ToString('N') + '.tmp')
    try {
        [IO.File]::WriteAllText($pending, $result)
        [IO.File]::Move($pending, (Join-Path $feed 'local-quota.json'), $true)
    } catch { Fail 6 'Could not update the local quota feed.' }
    finally { [IO.File]::Delete($pending) }
} finally { $lock.Dispose() }
exit 0
