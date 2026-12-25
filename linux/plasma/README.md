# KDE Plasma usage widget

A compact KDE Plasma 6 panel applet that shows remaining quota for OpenCode Go and OpenAI Codex. The backend is a one-shot Rust executable that reads the existing Hermes credential files and calls the two provider usage APIs directly — no persistent daemon and no extra login.

## Requirements

- KDE Plasma 6 (`kpackagetool6`, `plasmashell`)
- Hermes configured with `OPENCODE_GO_API_KEY` in `~/.hermes/.env` and/or a Codex OAuth login in `~/.hermes/auth.json`
- Rust toolchain (cargo) to build the backend
- `kpackagetool6` to install the applet
- Optional: the `NeoDunggeunmo Code` font for the pixel-style text (falls back to the system font when missing)

## Files

- `rust/` — Rust backend (`quota-widget-rs`): reads credentials, queries both usage endpoints in parallel, keeps a small cache, and prints one JSON document.
- `rattle/` — Rattle proof of the integer percentage conversion contract.
- `org.miriam.quotatile/` — Plasma applet (`metadata.json` and `contents/ui/*.qml`).

## Build and install backend

```sh
cd linux/plasma/rust
cargo build --release --locked
install -Dm755 target/release/quota-widget-rs ~/ShareDrive/Hermes/.hermes/tools/bin/quota-widget-data
```

The QML backend path is set in `org.miriam.quotatile/contents/ui/main.qml` (`backendPath`). Change it if you install `quota-widget-data` somewhere else.

## Install applet

```sh
kpackagetool6 --type Plasma/Applet --install linux/plasma/org.miriam.quotatile
systemctl --user restart plasma-plasmashell.service
```

Use `kpackagetool6 --type Plasma/Applet --upgrade linux/plasma/org.miriam.quotatile` after the first install. Then add **사용량** (`org.miriam.quotatile`) from *Add Widgets* to the panel.

## Behavior

- Panel view: narrow four-line readout (`Go 5h`, `주간`, `월간`, `Codex`).
- Click opens a vertical four-row popup with remaining reset time and a progress bar on every row.
- Refresh is on demand: hover, click, or popup open, with no background polling timer. Duplicate requests within 5 seconds are ignored and the backend cache is valid for 90 seconds.
- The Rust helper reads credentials from `$HERMES_HOME/.env` / `$HERMES_HOME/auth.json`, never writes tokens to the cache or stdout, and keeps only percentages and reset timestamps.
- It is a short-lived process: it exits as soon as JSON is printed, uses two small-stack worker threads for the parallel provider requests, caps response bodies at 128 KB, and skips HTTP/thread setup entirely on a cache hit.

## Performance on Miriam (measured)

| Case | Wall time | Peak RSS |
| --- | --- | --- |
| Cache hit | ~0.00 s | ~2.6–3.0 MB |
| Fresh API refresh (`--force`) | 0.42–0.51 s | ~5.5–5.9 MB |

The release profile uses `opt-level = "s"`, fat LTO, one codegen unit, aborting panics, and stripped symbols (binary ~1.7 MB). The previous Python + Hermes CLI path took 1.7–3.4 s and peaked around 111 MB.

## Verification

Rust unit tests:

```sh
cd linux/plasma/rust
cargo test --offline
```

Rattle contract proof (`rattle/src/lib.rt` proves that `remaining_hundredths` returns `10000 - used * 100` without overflow for `used ≤ 100`):

```sh
cd linux/plasma/rattle
# Edit MODULE.bazel local_path_override to point at your local anthropics/rattle checkout first.
bazel --output_user_root=/tmp/rattle-bazel build //:quota_core
```

The first build checks Rattle's standard-library theorems and takes about three minutes; later incremental runs take about two seconds. Changing the formula in `src/lib.rt` makes the proof step fail, confirming the contract is enforced.

## Environment overrides

| Variable | Default | Purpose |
| --- | --- | --- |
| `HERMES_HOME` | `~/.hermes` | Location of `.env` and `auth.json` |
| `OPENCODE_GO_API_KEY` | value in `$HERMES_HOME/.env` | Go API key override |
| `QUOTA_WIDGET_ROOT` | `~/ShareDrive/Hermes/.hermes` | Root for the default cache directory |
| `QUOTA_WIDGET_CACHE_DIR` | `$QUOTA_WIDGET_ROOT/cache/quotatile` | Cache directory |

## Manual backend test

```sh
~/ShareDrive/Hermes/.hermes/tools/bin/quota-widget-data --force
```

The command prints one JSON object containing `providers.go` (`five_hour`, `weekly`, `monthly`) and `providers.codex` (`weekly`).
