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

## Local direct retrieval (no phone required)

A Windows PC can read the quota of its own locally signed-in accounts, with no sender on another machine. This uses the official OpenCode v2 RPC from this plugin; it does not read tokens, cookies, or the credential database, and it never substitutes local estimates.

Prerequisites on that PC:

1. Install the OpenCode v2 CLI from <https://opencode.ai/docs/> and add this checkout's absolute path to the global `~/.config/opencode/opencode.json` `plugins` array, so `go-codex-quota.read` is registered.
2. In an interactive terminal on that PC, sign in the accounts whose quota should be shown:
   ```sh
   opencode auth login
   ```
   Choose **OpenCode Go** and paste the personal API key from the Console, then choose **OpenAI** and finish **Sign in with ChatGPT** (Codex OAuth). Verify with `opencode auth list`; do not paste its output into logs or issues.
3. Read and write the tile feed locally:
   ```powershell
   pwsh -NoProfile -File windows/live-tile/read-local-quota.ps1 |
     dotnet "C:\path\to\receiver\TilePublisher.dll" --receive
   ```

The reader prints only `checkedAt`, Go and Codex `windows[remainingPercent,resetsAt]`, or fixed error codes. It exits nonzero with no output when the CLI, plugin, or authenticated connections are unavailable. Run the reader tests with:

```powershell
pwsh -NoProfile -File windows/live-tile/tests/read-local-quota.test.ps1
```

A locally authenticated run has not been verified on the deployment machine. Keep the phone sender as the deployed fallback until local retrieval is confirmed there.
