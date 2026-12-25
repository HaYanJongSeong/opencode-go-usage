mod core;

use chrono::{Local, SecondsFormat, Utc};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CACHE_TTL_MS: i64 = 90_000;
const MAX_RESPONSE_BYTES: u64 = 128 * 1024;

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

fn hermes_home() -> PathBuf {
    std::env::var_os("HERMES_HOME")
        .map_or_else(|| home_dir().join(".hermes"), PathBuf::from)
}

fn cache_dir() -> PathBuf {
    if let Some(value) = std::env::var_os("QUOTA_WIDGET_CACHE_DIR") {
        return PathBuf::from(value);
    }
    if let Some(value) = std::env::var_os("QUOTA_WIDGET_ROOT") {
        return PathBuf::from(value).join("cache/quotatile");
    }
    home_dir().join("ShareDrive/Hermes/.hermes/cache/quotatile")
}

fn cache_file() -> PathBuf {
    cache_dir().join("usage-widget.json")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

fn env_value(path: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let mut value = None;
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches("export ");
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        if name.trim() != key {
            continue;
        }
        let candidate = rest.trim().trim_matches('"').trim_matches('\'');
        if !candidate.is_empty() {
            value = Some(candidate.to_string());
        }
    }
    value
}

fn load_go_key() -> Result<String, &'static str> {
    if let Ok(value) = std::env::var("OPENCODE_GO_API_KEY") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    env_value(&hermes_home().join(".env"), "OPENCODE_GO_API_KEY")
        .ok_or("go credential missing")
}

fn load_codex_token() -> Result<String, &'static str> {
    let text = fs::read_to_string(hermes_home().join("auth.json"))
        .map_err(|_| "codex credential file missing")?;
    let doc: Value = serde_json::from_str(&text).map_err(|_| "codex credential invalid")?;
    if let Some(token) = doc
        .get("providers")
        .and_then(|value| value.get("openai-codex"))
        .and_then(|value| value.get("tokens"))
        .and_then(|value| value.get("access_token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Ok(token.to_string());
    }
    if let Some(token) = doc
        .get("credential_pool")
        .and_then(|value| value.get("openai-codex"))
        .and_then(Value::as_array)
        .and_then(|entries| entries.iter().find_map(|entry| entry.get("access_token")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Ok(token.to_string());
    }
    Err("codex credential missing")
}

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(Duration::from_secs(8)))
        .build();
    config.into()
}

fn fetch_json(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
) -> Result<Value, &'static str> {
    let mut request = agent.get(url).header("Accept", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.call().map_err(|error| match error {
        ureq::Error::StatusCode(code) => match code {
            401 => "http 401",
            403 => "http 403",
            429 => "http 429",
            _ => "http error",
        },
        _ => "request failed",
    })?;
    if response.status() != 200 {
        return Err("http status");
    }
    let mut reader = response.body_mut().as_reader().take(MAX_RESPONSE_BYTES);
    let mut body = String::new();
    io::Read::read_to_string(&mut reader, &mut body).map_err(|_| "read failed")?;
    serde_json::from_str(&body).map_err(|_| "invalid json")
}

fn fetch_go(agent: ureq::Agent, key: String) -> Result<Map<String, Value>, String> {
    let auth = format!("Bearer {key}");
    let body = fetch_json(
        &agent,
        core::GO_URL,
        &[
            ("Authorization", &auth),
            ("User-Agent", "quota-widget-rust/0.1"),
        ],
    )
    .map_err(|error| format_error("go", error))?;
    core::parse_go(&body).map_err(|error| format_error("go", error))
}

fn fetch_codex(agent: ureq::Agent, token: String) -> Result<Map<String, Value>, String> {
    let auth = format!("Bearer {token}");
    let (account, residency) = core::codex_identity(&token);
    let mut headers: Vec<(&str, &str)> = vec![
        ("Authorization", &auth),
        ("User-Agent", "codex-cli"),
    ];
    if let Some(account) = account.as_deref() {
        headers.push(("ChatGPT-Account-ID", account));
    }
    if let Some(residency) = residency.as_deref() {
        headers.push(("x-openai-internal-codex-residency", residency));
    }
    let body = fetch_json(&agent, core::CODEX_URL, &headers)
        .map_err(|error| format_error("codex", error))?;
    core::parse_codex(&body, Utc::now()).map_err(|error| format_error("codex", error))
}

fn format_error(provider: &str, error: &str) -> String {
    format!("{provider}: {error}")
}

fn read_cache() -> Option<Value> {
    let text = fs::read_to_string(cache_file()).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value.is_object().then_some(value)
}

fn write_cache(value: &Value) {
    let directory = cache_dir();
    if fs::create_dir_all(&directory).is_err() {
        return;
    }
    let _ = fs::set_permissions(&directory, fs::Permissions::from_mode(0o700));
    let temp = directory.join(format!(".usage-widget.{}.tmp", std::process::id()));
    let serialized = serde_json::to_string(value);
    let Ok(serialized) = serialized else { return };
    if fs::write(&temp, serialized).is_err() {
        return;
    }
    let _ = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
    let _ = fs::rename(&temp, cache_file());
}

fn print_value(value: &Value) {
    if let Ok(text) = serde_json::to_string(value) {
        println!("{text}");
    }
}

fn run() {
    let force = std::env::args().any(|argument| argument == "--force");
    let previous = read_cache();
    if !force {
        if let Some(previous) = previous.as_ref() {
            let updated = previous.get("updated_ms").and_then(Value::as_i64).unwrap_or(0);
            let age = now_ms() - updated;
            if updated > 0 && (0..CACHE_TTL_MS).contains(&age) {
                print_value(previous);
                return;
            }
        }
    }

    let mut errors: Vec<String> = Vec::new();
    let mut providers: Map<String, Value> = previous
        .as_ref()
        .and_then(|value| value.get("providers"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let client = agent();
    let go_result = load_go_key().map_err(|error| format_error("go", error));
    let codex_result = load_codex_token().map_err(|error| format_error("codex", error));

    let (go_fetch, codex_fetch) = std::thread::scope(|scope| {
        // Small stacks: this is a short-lived one-shot process, not a daemon.
        let go_worker = std::thread::Builder::new()
            .name("go-usage".into())
            .stack_size(256 * 1024)
            .spawn_scoped(scope, || match go_result {
                Ok(key) => fetch_go(client.clone(), key),
                Err(error) => Err(error),
            });
        let codex_worker = std::thread::Builder::new()
            .name("codex-usage".into())
            .stack_size(256 * 1024)
            .spawn_scoped(scope, || match codex_result {
                Ok(token) => fetch_codex(client.clone(), token),
                Err(error) => Err(error),
            });
        let go_fetch = match go_worker {
            Ok(handle) => handle.join().unwrap_or_else(|_| Err("go: thread failed".into())),
            Err(_) => Err("go: thread spawn failed".into()),
        };
        let codex_fetch = match codex_worker {
            Ok(handle) => handle.join().unwrap_or_else(|_| Err("codex: thread failed".into())),
            Err(_) => Err("codex: thread spawn failed".into()),
        };
        (go_fetch, codex_fetch)
    });

    match go_fetch {
        Ok(windows) => {
            providers.insert("go".into(), Value::Object(windows));
        }
        Err(error) => errors.push(error),
    }
    match codex_fetch {
        Ok(windows) => {
            providers.insert("codex".into(), Value::Object(windows));
        }
        Err(error) => errors.push(error),
    }

    let result = if providers.is_empty() {
        json!({
            "ok": false,
            "updated_ms": 0,
            "fetched_at": Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
            "providers": {},
            "errors": if errors.is_empty() { vec!["no provider data".to_string()] } else { errors }
        })
    } else {
        let result = json!({
            "ok": true,
            "updated_ms": now_ms(),
            "fetched_at": Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
            "providers": Value::Object(providers),
            "errors": errors
        });
        write_cache(&result);
        result
    };
    print_value(&result);
}

fn main() {
    // The widget expects a JSON document on stdout even when a credential or
    // transport fails; never print token material to stderr.
    run();
}
