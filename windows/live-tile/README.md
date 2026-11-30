# Windows 10 Start menu quota tile

Pin **OpenCode 사용량** to Start to see Go and Codex remaining percentages without opening a window. The tile fits NeoDunggeunmo Code text to medium and wide layouts. It does not show reset times. When a reading is older than two minutes, the tile keeps the last valid percentages and adds `(지난 값)` to the Go row, so they are never mistaken for current values. `조회 필요` appears only when no usable reading has arrived yet. Windows 11 does not support these Live Tiles.

## Build and install

Build on Windows with the .NET 9 SDK and Windows SDK. Install NeoDunggeunmo Code separately; this repository does not distribute the font. From this directory:

```powershell
dotnet run --project tests/TileContent.Tests.csproj
dotnet publish TilePublisher.csproj -c Release -r win-x64 --self-contained true -p:TileWindowless=true -o stage
python make-placeholder-assets.py stage/Assets
Copy-Item AppxManifest.xml stage/AppxManifest.xml
```

The generated assets are placeholders. Use visible fallback artwork in `Assets/Medium.png` and `Assets/Wide.png` before distributing a package. Set the staged manifest's `Publisher` to the subject of your approved code-signing certificate. Pack with `MakeAppx pack /d stage /p QuotaTile.msix`, sign and verify with the Windows SDK's SignTool, then install the trusted package with `Add-AppxPackage`. Do not disable signature verification or add Defender exclusions.

Run the installed app once and pin it to Start. The windowless watcher must be running in the logged-in Windows session; configure it to launch at sign-in if you want updates after login.

## Send fresh readings

The sender uses the existing registered OpenCode service on the source machine. It reads `go-codex-quota.read` without a model call, filters the response, and sends only quota data over SSH. It does not copy OpenCode or browser credentials to Windows or open another listening port.

Build a separate receiver on Windows with `dotnet build TilePublisher.csproj -c Release -o receiver`. On the source machine, set the destination to an SSH alias whose host key you have verified, and set the command to the absolute path to the receiver DLL on Windows:

```sh
export OPENCODE_QUOTA_SSH_DESTINATION=quota-pc
export OPENCODE_QUOTA_SSH_COMMAND='dotnet "C:\QuotaTile\receiver\TilePublisher.dll" --receive'
bash send-quota.sh 1       # Verify one transmission
bash send-quota.sh --start # Start detached polling, roughly once per minute
```

The sender must keep running on the source machine for the tile to stay current. Set both variables each time you start it, including after a reboot. If the sender stops, the tile keeps the last reading with the `(지난 값)` marker until a fresh one arrives.

## Local auto-refresh (no phone required)

Use a stable checkout on each Windows PC, PowerShell 7.5+, and the absolute path to its OpenCode v2 CLI executable (verified RPC shape: v2.2.5). Sign into OpenCode Go and OpenAI (ChatGPT OAuth) using the CLI as the same Windows user who runs the tile. The reader loads this checkout in a process-local plugin configuration and calls the standalone RPC; no global plugin change, managed service, or credential copy is required.

1. Build, sign, and install the updated watcher as described above. Keep it running in the signed-in session. Leave the existing feed in place until local preflight succeeds.
2. From PowerShell 7 in `windows/live-tile`, set `$cli` to the verified full path to `opencode.exe`, then run:
   ```powershell
   .\read-local-quota.ps1 -OpenCodeExe $cli
   .\install-local-refresh.ps1 -OpenCodeExe $cli
   ```
   The first command is an optional one-shot check that prints only a sanitized snapshot. The installer first seeds `local-quota.json`; only after successful task registration does it opt the watcher into local data. The passwordless, windowless, per-user task runs at sign-in and roughly once per minute while signed in. Keep the checkout and CLI at the same paths. Do not weaken execution or script policies if the task is blocked.
3. Verify `LastTaskResult` is `0` and the local feed advances over two polling intervals, then confirm the pinned tile updates. A failed refresh retains the last good local snapshot and its original timestamp; after two minutes the watcher marks it stale. While opted in, incoming SSH writes to `quota.json` never override local data or provide fallback.

```powershell
$task = 'OpenCodeQuotaTileLocal-' + [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
Get-ScheduledTaskInfo -TaskName $task | Select-Object LastRunTime, LastTaskResult, NextRunTime
$feed = Join-Path $env:LOCALAPPDATA 'OpenCodeQuotaTileFeed'
Get-Item (Join-Path $feed 'local-quota.json') | Select-Object LastWriteTime
```

To switch back, unregister that user's local task and rename the opt-in marker. Both saved feeds remain intact. If reinstalling later, the installer will seed and opt in again.

```powershell
Unregister-ScheduledTask -TaskName $task  # confirm only the named local quota task
Rename-Item -LiteralPath (Join-Path $feed 'local.enabled') -NewName ('local.disabled-' + [guid]::NewGuid().ToString('N'))
```

Run the mocked reader tests from this directory with `pwsh -NoProfile -File tests/read-local-quota.test.ps1`. The tile tests above cover feed switch-over and rollback.
