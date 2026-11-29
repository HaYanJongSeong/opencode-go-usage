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
