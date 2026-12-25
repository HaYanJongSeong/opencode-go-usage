# KDE Plasma usage widget

A compact KDE Plasma 6 panel applet that shows remaining quota for OpenCode Go and OpenAI Codex. It reuses the Hermes `usage` command, so no extra API token or login is needed.

## Requirements

- KDE Plasma 6 (`kpackagetool6`, `plasmashell`)
- Hermes CLI configured for the `opencode-go` and `openai-codex` providers
- Python 3.10+
- Optional: the `NeoDunggeunmo Code` font for the pixel-style text (falls back to the system font when missing)

## Files

- `quota-widget-data` — backend executable. It calls `hermes usage --provider ... --json`, caches only percentages and reset timestamps, and prints one JSON document for QML.
- `org.miriam.quotatile/` — Plasma applet (`metadata.json` and `contents/ui/*.qml`).

## Install

```sh
# 1. Install the backend
install -Dm755 linux/plasma/quota-widget-data ~/ShareDrive/Hermes/.hermes/tools/bin/quota-widget-data

# 2. Install the applet (use --upgrade after the first install)
kpackagetool6 --type Plasma/Applet --install linux/plasma/org.miriam.quotatile

# 3. Reload Plasma
systemctl --user restart plasma-plasmashell.service
```

Then add **사용량** (`org.miriam.quotatile`) from *Add Widgets* to the panel.

The QML backend path is set in `org.miriam.quotatile/contents/ui/main.qml` (`backendPath`). Change it if you install `quota-widget-data` somewhere other than `~/ShareDrive/Hermes/.hermes/tools/bin/quota-widget-data`.

## Behavior

- Panel view: narrow four-line readout (`Go 5h`, `주간`, `월간`, `Codex`).
- Click opens a vertical four-row popup with remaining reset time and a progress bar on every row.
- Refresh is on demand: hover, click, popup open, or panel visibility change. There is no background polling timer; duplicate requests within 5 seconds are ignored and the backend cache is valid for 90 seconds.
- The cache stores only percentages and reset timestamps, never API credentials or raw provider responses.

## Environment overrides

| Variable | Default | Purpose |
| --- | --- | --- |
| `HERMES_BIN` | `~/.local/bin/hermes` | Hermes CLI executable |
| `QUOTA_WIDGET_ROOT` | `~/ShareDrive/Hermes/.hermes` | Root for the default cache directory |
| `QUOTA_WIDGET_CACHE_DIR` | `$QUOTA_WIDGET_ROOT/cache/quotatile` | Cache directory |

## Manual backend test

```sh
~/ShareDrive/Hermes/.hermes/tools/bin/quota-widget-data --force
```

The command prints one JSON object containing `providers.go` (`five_hour`, `weekly`, `monthly`) and `providers.codex` (`weekly`).
