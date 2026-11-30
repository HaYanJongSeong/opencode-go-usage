$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

$reader = Join-Path (Split-Path -Parent $PSScriptRoot) 'read-local-quota.ps1'
if (-not (Test-Path -LiteralPath $reader)) { throw "Reader not found: $reader" }

$tmp = Join-Path $env:TEMP ('quota-reader-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
$originalPath = $env:PATH
$pwsh = 'C:\Program Files\PowerShell\7\pwsh.exe'

function Write-Fake([string]$body) {
    [IO.File]::WriteAllText((Join-Path $tmp 'opencode.cmd'), $body, [Text.UTF8Encoding]::new($false))
}
function Invoke-Reader {
    $out = Join-Path $tmp 'out.txt'
    $err = Join-Path $tmp 'err.txt'
    & $pwsh -NoLogo -NoProfile -NonInteractive -File $reader > $out 2> $err
    $code = $LASTEXITCODE
    return @{ Code = $code; Out = [IO.File]::ReadAllText($out); Err = [IO.File]::ReadAllText($err) }
}
function Assert([bool]$ok, [string]$message) { if (-not $ok) { throw "FAIL: $message" } }

try {
    $env:PATH = "$tmp;$originalPath"
    $env:FAKE_QUOTA_MODE = 'ok'
    Write-Fake @'
@echo off
if "%FAKE_QUOTA_MODE%"=="fail" (
  echo RAW_RPC_SECRET 1>&2
  exit /b 7
)
if "%FAKE_QUOTA_MODE%"=="bad" (
  echo not-json
  exit /b 0
)
echo {"checkedAt":"2026-11-30T00:00:00Z","go":{"label":"LeakLabel","windows":[{"name":"5h","remainingPercent":93.9,"resetsAt":"2026-11-30T05:00:00Z","access":"SHOULD_NOT_LEAK"}]},"codex":{"label":"X","windows":[{"remainingPercent":78,"resetsAt":null,"token":"SHOULD_NOT_LEAK"}]},"secret":"SHOULD_NOT_LEAK"}
exit /b 0
'@
    $r = Invoke-Reader
    Assert ($r.Code -eq 0) "success exit was $($r.Code): $($r.Err)"
    $j = $r.Out | ConvertFrom-Json
    Assert ($j.go.windows[0].remainingPercent -eq 93.9) 'Go remaining percent lost.'
    Assert ($j.codex.windows[0].remainingPercent -eq 78) 'Codex remaining percent lost.'
    Assert ($null -eq $j.codex.windows[0].resetsAt) 'Null reset time changed.'
    Assert ($r.Out -notmatch 'SHOULD_NOT_LEAK') 'Secret marker leaked into stdout.'
    Assert ($r.Out -notmatch 'LeakLabel') 'Unsanitized label leaked into stdout.'
    Assert ($r.Out -notmatch 'access|token') 'Unsanitized field names leaked into stdout.'

    $env:FAKE_QUOTA_MODE = 'fail'
    $r = Invoke-Reader
    Assert ($r.Code -ne 0) 'RPC failure must exit nonzero.'
    Assert ($r.Out.Trim().Length -eq 0) 'RPC failure must not emit a snapshot.'
    Assert ($r.Err -notmatch 'RAW_RPC_SECRET') 'Raw RPC error leaked into stderr.'
    Assert ($r.Err -match 'unavailable') 'Fixed failure message missing.'

    $env:FAKE_QUOTA_MODE = 'bad'
    $r = Invoke-Reader
    Assert ($r.Code -ne 0) 'Malformed RPC output must exit nonzero.'
    Assert ($r.Out.Trim().Length -eq 0) 'Malformed RPC output must not emit a snapshot.'

    $empty = Join-Path $tmp 'empty'
    New-Item -ItemType Directory -Path $empty | Out-Null
    $env:PATH = $empty
    $r = Invoke-Reader
    Assert ($r.Code -ne 0) 'Missing CLI must exit nonzero.'
    Assert ($r.Out.Trim().Length -eq 0) 'Missing CLI must not emit a snapshot.'
    Assert ($r.Err -match 'not available') 'Missing CLI message missing.'
}
finally {
    $env:PATH = $originalPath
    Remove-Item Env:FAKE_QUOTA_MODE -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Output 'PASS: local RPC reader normalizes real fields, drops extra fields, and fails closed.'
exit 0
