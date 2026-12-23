#![forbid(unsafe_code)]
use chrono::{DateTime, Duration as ChronoDuration, SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
    time::Duration,
};

const GO_URL: &str = "https://opencode.ai/console/api/go/status";
const CODEX_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const MAX_RESPONSE: usize = 128 * 1024;

#[derive(Serialize)]
struct Snapshot {
    #[serde(rename = "checkedAt")]
    checked_at: String,
    go: Provider,
    codex: Provider,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Provider {
    Error { error: ErrorCode },
    Usage { windows: Vec<Window> },
}

#[derive(Serialize)]
struct ErrorCode {
    code: &'static str,
}

#[derive(Serialize)]
struct Window {
    name: String,
    #[serde(rename = "usedPercent")]
    used_percent: f64,
    #[serde(rename = "remainingPercent")]
    remaining_percent: f64,
    #[serde(rename = "resetsAt")]
    resets_at: Option<String>,
}

#[derive(Deserialize)]
struct Row {
    integration_id: String,
    value: String,
}

#[derive(Deserialize)]
struct Credential {
    #[serde(rename = "type")]
    kind: String,
    access: Option<String>,
    expires: Option<i64>,
    metadata: Option<Metadata>,
}

#[derive(Deserialize)]
struct Metadata {
    server: Option<String>,
    #[serde(rename = "orgID")]
    org_id: Option<String>,
    #[serde(rename = "accountID")]
    account_id: Option<String>,
}

struct GoAuth {
    token: String,
    org_id: Option<String>,
}

struct CodexAuth {
    token: String,
    account_id: String,
}

fn integer(value: Option<&Value>) -> Option<u128> {
    match value? {
        Value::Number(n) => n.as_u64().map(u128::from),
        Value::String(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
        _ => None,
    }
}

fn remaining_percent(used_micro: u128, limit_micro: u128) -> Option<(f64, f64)> {
    if limit_micro == 0 {
        return None;
    }
    let hundredths = if used_micro >= limit_micro {
        10_000u128
    } else {
        used_micro
            .checked_mul(10_000)?
            .checked_add(limit_micro / 2)?
            .checked_div(limit_micro)?
    };
    let used = f64::from(u32::try_from(hundredths).ok()?) / 100.0;
    let remaining = ((100.0 - used) * 100.0).round() / 100.0;
    (used.is_finite() && remaining.is_finite() && (0.0..=100.0).contains(&used) && (0.0..=100.0).contains(&remaining))
        .then_some((used, remaining))
}

fn read_json(url: &str, token: &str, extra: Option<(&str, &str)>) -> Result<Value, &'static str> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build();
    let authorization = format!("Bearer {token}");
    let mut request = agent
        .get(url)
        .set("Authorization", &authorization)
        .set("Accept", "application/json");
    if let Some((name, value)) = extra {
        request = request.set(name, value);
    }
    let response = request.call().map_err(|_| "request failed")?;
    if response.status() != 200 {
        return Err("http status");
    }
    let mut bytes = Vec::with_capacity(4096);
    response
        .into_reader()
        .take((MAX_RESPONSE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "read failed")?;
    if bytes.len() > MAX_RESPONSE {
        return Err("response too large");
    }
    serde_json::from_slice(&bytes).map_err(|_| "invalid json")
}

fn go_json(auth: &GoAuth) -> Result<Value, &'static str> {
    let extra = auth.org_id.as_deref().map(|id| ("x-org-id", id));
    read_json(GO_URL, &auth.token, extra)
}

fn codex_json(auth: &CodexAuth) -> Result<Value, &'static str> {
    read_json(CODEX_URL, &auth.token, Some(("ChatGPT-Account-Id", &auth.account_id)))
}

fn parse_go(body: &Value) -> Result<Provider, &'static str> {
    if body.get("access").is_none_or(Value::is_null) {
        if body.get("resumability").and_then(Value::as_str) == Some("access-ended") {
            return Ok(Provider::Error { error: ErrorCode { code: "expired" } });
        }
        return Err("go access missing");
    }
    let meters = body
        .pointer("/access/meters")
        .and_then(Value::as_object)
        .ok_or("go meters missing")?;
    let mut windows = Vec::new();
    for (key, name) in [("fiveHour", "5h"), ("week", "주간"), ("month", "월간")] {
        let Some(meter) = meters.get(key) else { continue };
        if meter.is_null() {
            continue;
        }
        let used = integer(meter.get("usedMicroCents")).ok_or("bad used cents")?;
        let limit = integer(meter.get("limitMicroCents")).ok_or("bad limit cents")?;
        let (used_pct, remaining) = remaining_percent(used, limit).ok_or("bad percent")?;
        let resets_at = match meter.get("resetsAt") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(
                DateTime::parse_from_rfc3339(text)
                    .map_err(|_| "bad resetsAt")?
                    .with_timezone(&Utc)
                    .to_rfc3339_opts(SecondsFormat::Millis, true),
            ),
            _ => return Err("bad resetsAt"),
        };
        windows.push(Window {
            name: name.to_string(),
            used_percent: used_pct,
            remaining_percent: remaining,
            resets_at,
        });
    }
    if windows.is_empty() {
        return Err("go windows missing");
    }
    Ok(Provider::Usage { windows })
}

fn codex_window(meter: &Value, prefix: &str, now: DateTime<Utc>) -> Result<Window, &'static str> {
    let used = meter
        .get("used_percent")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
        .ok_or("bad used percent")?;
    let seconds = meter
        .get("limit_window_seconds")
        .and_then(Value::as_i64)
        .filter(|v| *v > 0)
        .ok_or("bad window size")?;
    let label = if seconds % 86_400 == 0 {
        format!("{prefix}{}d", seconds / 86_400)
    } else if seconds % 3_600 == 0 {
        format!("{prefix}{}h", seconds / 3_600)
    } else {
        format!("{prefix}{seconds}s")
    };
    let reset_at = if let Some(seconds) = meter.get("reset_at").and_then(Value::as_i64) {
        DateTime::<Utc>::from_timestamp(seconds, 0).ok_or("bad reset_at")?
    } else if let Some(seconds) = meter.get("reset_after_seconds").and_then(Value::as_i64).filter(|v| *v >= 0) {
        now + ChronoDuration::seconds(seconds)
    } else {
        return Err("reset missing");
    };
    let remaining = ((100.0 - used) * 100.0).round() / 100.0;
    if !remaining.is_finite() || !(0.0..=100.0).contains(&remaining) {
        return Err("bad percent");
    }
    Ok(Window {
        name: label,
        used_percent: used,
        remaining_percent: remaining,
        resets_at: Some(reset_at.to_rfc3339_opts(SecondsFormat::Millis, true)),
    })
}

fn parse_codex(body: &Value, now: DateTime<Utc>) -> Result<Provider, &'static str> {
    let rate_limit = body
        .get("rate_limit")
        .and_then(Value::as_object)
        .ok_or("codex rate_limit missing")?;
    let mut windows = Vec::new();
    for key in ["primary_window", "secondary_window"] {
        if let Some(meter) = rate_limit.get(key).filter(|v| !v.is_null()) {
            windows.push(codex_window(meter, "", now)?);
        }
    }
    if let Some(additional) = body.get("additional_rate_limits").and_then(Value::as_array) {
        for item in additional {
            let Some(extra) = item.get("rate_limit").and_then(Value::as_object) else { continue };
            for key in ["primary_window", "secondary_window"] {
                let Some(meter) = extra.get(key).filter(|v| !v.is_null()) else { continue };
                if meter.get("used_percent").and_then(Value::as_f64).is_none()
                    || meter.get("limit_window_seconds").and_then(Value::as_i64).is_none()
                {
                    continue;
                }
                if let Ok(window) = codex_window(meter, "추가 ", now) {
                    windows.push(window);
                }
            }
        }
    }
    if windows.is_empty() {
        return Err("codex windows missing");
    }
    Ok(Provider::Usage { windows })
}

fn credentials(now_ms: i64) -> Result<(GoAuth, CodexAuth), &'static str> {
    let home = std::env::var_os("USERPROFILE").ok_or("USERPROFILE missing")?;
    let path: PathBuf = PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("opencode")
        .join("opencode.db");
    if !fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
        return Err("opencode credential store missing");
    }
    let connection = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| "credential store open failed")?;
    connection
        .busy_timeout(Duration::from_secs(1))
        .map_err(|_| "credential store busy")?;
    let mut statement = connection
        .prepare("SELECT integration_id, value FROM credential WHERE active = 1")
        .map_err(|_| "credential query failed")?;
    let rows = statement
        .query_map([], |row| {
            Ok(Row {
                integration_id: row.get(0)?,
                value: row.get(1)?,
            })
        })
        .map_err(|_| "credential query failed")?;
    let mut go = None;
    let mut codex = None;
    for row in rows {
        let row = row.map_err(|_| "credential row failed")?;
        if row.integration_id != "opencode" && row.integration_id != "openai" {
            continue;
        }
        let Ok(cred) = serde_json::from_str::<Credential>(&row.value) else { continue };
        if cred.kind != "oauth" {
            continue;
        }
        let Some(access) = cred.access.filter(|s| !s.is_empty()) else { continue };
        let Some(expires) = cred.expires else { continue };
        if expires <= now_ms.saturating_add(30_000) {
            continue;
        }
        let metadata = cred.metadata.unwrap_or(Metadata {
            server: None,
            org_id: None,
            account_id: None,
        });
        if row.integration_id == "opencode" {
            if metadata.server.as_deref() != Some("https://opencode.ai/console") {
                continue;
            }
            go = Some(GoAuth {
                token: access,
                org_id: metadata.org_id.filter(|s| !s.is_empty()),
            });
        } else if row.integration_id == "openai" {
            let Some(account_id) = metadata.account_id.filter(|s| !s.is_empty()) else { continue };
            codex = Some(CodexAuth {
                token: access,
                account_id,
            });
        }
    }
    let go = go.ok_or("no current opencode oauth credential")?;
    let codex = codex.ok_or("no current openai oauth credential")?;
    Ok((go, codex))
}

fn run() -> Result<(), &'static str> {
    let now = Utc::now();
    let (go_auth, codex_auth) = credentials(now.timestamp_millis())?;
    let (go_result, codex_result) = std::thread::scope(|scope| {
        let go = scope.spawn(|| go_json(&go_auth).and_then(|body| parse_go(&body)));
        let codex = scope.spawn(|| codex_json(&codex_auth).and_then(|body| parse_codex(&body, now)));
        (
            go.join().unwrap_or(Err("go thread failed")),
            codex.join().unwrap_or(Err("codex thread failed")),
        )
    });
    let snapshot = Snapshot {
        checked_at: now.to_rfc3339_opts(SecondsFormat::Millis, true),
        go: go_result?,
        codex: codex_result?,
    };
    let mut output = serde_json::to_vec(&snapshot).map_err(|_| "serialize failed")?;
    if output.len() > 16_384 {
        return Err("snapshot too large");
    }
    output.push(b'\n');
    io::stdout().write_all(&output).map_err(|_| "write failed")?;
    Ok(())
}

fn main() {
    if let Err(message) = run() {
        let _ = writeln!(io::stderr(), "quota reader failed: {message}");
        std::process::exit(1);
    }
}
