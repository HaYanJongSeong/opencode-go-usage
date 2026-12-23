# Windows 10 Start menu quota tile

Pin **OpenCode 사용량** to Start to see Go (5h / weekly / monthly) and Codex remaining percentages without opening a window. The tile uses NeoDunggeunmo Code for medium and wide layouts. Windows 11 does not support these Live Tiles.

## Behavior

- After a reboot, open Start and **click the pinned tile once**. No window appears; `StartOnly.exe` starts in the background and waits for the Windows key.
- Pressing Windows key makes `StartOnly.exe` launch `TilePublisher.exe --refresh`.
- `TilePublisher.exe` first publishes the last saved reading from `%LOCALAPPDATA%\OpenCodeQuotaTileFeed\local-quota.json` (measured ~22 ms inside the process), then refreshes from the local OpenCode accounts and publishes again only if the values changed.
- A reading older than two minutes is shown with `(지난 값)` until a new reading arrives. `조회 필요` appears only when no usable reading has been received yet.
- There is no logon scheduled task. The detector only runs after the tile is clicked, and a mutex prevents duplicate instances.

## Layout

- `StartOnly.cpp` — windowless C++ detector; polls Windows key state with `GetAsyncKeyState` and launches `TilePublisher.exe --refresh <tick>`.
- `TilePublisher.cs` — NativeAOT C# publisher; renders PNG tiles, calls `TileUpdateManager.CreateTileUpdaterForApplication().Update(...)` once, and records status in package `LocalState`.
- `TileContent.cs`, `TileImages.cs` — tile values, stale rules and PNG rendering.
- `reader/` — Rust `quota-reader.exe`. Reads the local OpenCode SQLite credential rows read-only and calls the OpenCode Go status and Codex usage endpoints in parallel. Never print its output or credentials.
- `AppxManifest.xml` — package manifest `OpenCode.QuotaTile` / AppId `QuotaTile`, entry point `StartOnly.exe`.
- `TilePublisherAot.csproj` — NativeAOT publisher project.

`quota-reader-open.exe` in older packages was a legacy fallback. The direct Rust reader is the primary path; a missing fallback is harmless.

## Critical tile rule

Keep exactly one plain, non-queued `TileNotification` update. **Never call `TileUpdater.Clear()` or `EnableNotificationQueue()` on the pinned production tile.** A `Clear()` call on 2026-12-23 left the Windows Push Notification (WPN) handler 186 stuck: `Update()` still returned `setting=Enabled`, but no notification rows or delivery events were created and the tile stayed on the manifest default `Assets\Medium.png` (`조회 필요`). Package updates did not recover it; the fix was `Remove-AppxPackage` → `Add-AppxPackage` → pin the tile again.

## Build

Prerequisites: .NET 9 SDK, Windows SDK (MakeAppx/SignTool), MSVC Build Tools, Rust toolchain, and the NeoDunggeunmo Code font (`neodgm_code.ttf`, not distributed here).

```powershell
dotnet run --project tests/TileContent.Tests.csproj
dotnet publish TilePublisherAot.csproj -c Release -r win-x64 -p:TileWindowless=true -p:PublishAot=true -o out
cargo build --release --locked --offline --manifest-path reader/Cargo.toml
```

Build `StartOnly.exe` from a Developer Command Prompt:

```bat
cl /nologo /std:c++17 /EHsc /O1 /MT StartOnly.cpp /link /subsystem:windows user32.lib
```

Stage the package with `AppxManifest.xml`, `Assets/` (`Small.png`, `Medium.png`, `Wide.png`, `Store.png`), `StartOnly.exe`, `TilePublisher.exe`, `quota-reader.exe`, and optionally `quota-reader-open.exe`. Pack with `makeappx.exe pack /d stage /p manual.msix /o`, sign with `signtool.exe sign /fd SHA256 /sha1 <your-cert-thumbprint> manual.msix`, verify with `signtool.exe verify /pa manual.msix`, then install with `Add-AppxPackage -Path manual.msix`.

Keep `AppxManifest.xml` UTF-8 without a BOM; PowerShell `Set-Content -Encoding utf8` adds a BOM and causes MakeAppx error `0x80080204`.

## Verify

- Publisher status: `%LOCALAPPDATA%\Packages\OpenCode.QuotaTile_b4bwgjge8dcjj\LocalState\start-status.txt`
- Immediate cached update: same folder `fast-status.txt` (`fast via=cache ... workMs=... totalMs=...`)
- Detector log: same folder `start-only.log`
- Start-menu screenshot alone is the proof that the tile visibly changed; a successful status log is not enough.
