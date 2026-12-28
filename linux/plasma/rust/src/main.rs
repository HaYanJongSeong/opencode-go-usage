mod core;

use chrono::{Local, SecondsFormat};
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

fn fetch_go(agent: &ureq::Agent, key: &str) -> Result<Map<String, Value>, String> {
    let auth = format!("Bearer {key}");
    let body = fetch_json(
        agent,
        core::GO_URL,
        &[
            ("Authorization", &auth),
            ("User-Agent", "quota-widget-rust/0.1"),
        ],
    )
    .map_err(|error| format_error("go", error))?;
    core::parse_go(&body).map_err(|error| format_error("go", error))
}

fn format_error(provider: &str, error: &str) -> String {
    format!("{provider}: {error}")
}

fn read_cache() -> Option<Value> {
    let text = fs::read_to_string(cache_file()).ok()?;
    let mut value: Value = serde_json::from_str(&text).ok()?;
    if !value.is_object() {
        return None;
    }
    if let Some(providers) = value.get_mut("providers").and_then(Value::as_object_mut) {
        providers.remove("codex");
    }
    Some(value)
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

    let previous_go = previous
        .as_ref()
        .and_then(|value| value.get("providers"))
        .and_then(|value| value.get("go"))
        .cloned();
    let mut errors: Vec<String> = Vec::new();
    let mut providers: Map<String, Value> = Map::new();

    let fetched = load_go_key()
        .map_err(|error| format_error("go", error))
        .and_then(|key| fetch_go(&agent(), &key));
    match fetched {
        Ok(windows) => {
            providers.insert("go".into(), Value::Object(windows));
        }
        Err(error) => {
            errors.push(error);
            if let Some(old) = previous_go {
                providers.insert("go".into(), old);
            }
        }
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
