use chrono::{DateTime, Duration, SecondsFormat, Utc};
use serde_json::{Map, Value};

pub const GO_URL: &str = "https://opencode.ai/zen/go/v1/usage";
pub const CODEX_URL: &str = "https://chatgpt.com/backend-api/wham/usage";

#[derive(Debug, Clone)]
pub struct Window {
    pub used: f64,
    pub remaining: f64,
    pub resets_at: Option<String>,
}

impl Window {
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("used".into(), Value::from(self.used));
        map.insert("remaining".into(), Value::from(self.remaining));
        map.insert(
            "resets_at".into(),
            self.resets_at
                .as_ref()
                .map_or(Value::Null, |value| Value::String(value.clone())),
        );
        Value::Object(map)
    }
}

pub fn used_to_remaining(used: f64) -> Option<f64> {
    if !used.is_finite() || !(0.0..=100.0).contains(&used) {
        return None;
    }
    let remaining = ((100.0 - used) * 100.0).round() / 100.0;
    (remaining.is_finite() && (0.0..=100.0).contains(&remaining)).then_some(remaining)
}

fn window_from_percent(percent: Option<&Value>, resets_at: Option<&Value>) -> Result<Option<Window>, &'static str> {
    let Some(percent) = percent else {
        return Ok(None);
    };
    if percent.is_null() {
        return Ok(None);
    }
    let used = percent.as_f64().ok_or("bad percent")?;
    let remaining = used_to_remaining(used).ok_or("bad percent")?;
    let resets_at = match resets_at {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.is_empty() => {
            // Keep an RFC 3339 timestamp (or a parseable equivalent) only.
            DateTime::parse_from_rfc3339(text).map_err(|_| "bad reset time")?;
            Some(text.clone())
        }
        _ => return Err("bad reset time"),
    };
    Ok(Some(Window {
        used,
        remaining,
        resets_at,
    }))
}

pub fn parse_go(body: &Value) -> Result<Map<String, Value>, &'static str> {
    let usage = body
        .get("usage")
        .and_then(Value::as_object)
        .ok_or("go usage missing")?;
    let mut out = Map::new();
    for (api_key, widget_key) in [
        ("rolling", "five_hour"),
        ("weekly", "weekly"),
        ("monthly", "monthly"),
    ] {
        let entry = usage.get(api_key);
        let percent = entry.and_then(|item| item.get("percent"));
        let resets_at = entry.and_then(|item| item.get("resetsAt"));
        if let Some(window) = window_from_percent(percent, resets_at)? {
            out.insert(widget_key.into(), window.to_value());
        }
    }
    if out.is_empty() {
        return Err("go windows missing");
    }
    Ok(out)
}

fn codex_window_reset(window: &Value, now: DateTime<Utc>) -> Option<String> {
    if let Some(epoch) = window.get("reset_at").and_then(Value::as_i64) {
        return DateTime::<Utc>::from_timestamp(epoch, 0)
            .map(|value| value.to_rfc3339_opts(SecondsFormat::Secs, true));
    }
    let after = window.get("reset_after_seconds").and_then(Value::as_i64)?;
    if after < 0 {
        return None;
    }
    Some((now + Duration::seconds(after)).to_rfc3339_opts(SecondsFormat::Secs, true))
}

pub fn parse_codex(body: &Value, now: DateTime<Utc>) -> Result<Map<String, Value>, &'static str> {
    let rate_limit = body
        .get("rate_limit")
        .and_then(Value::as_object)
        .ok_or("codex rate_limit missing")?;
    let mut candidates: Vec<&Value> = Vec::new();
    for key in ["primary_window", "secondary_window"] {
        if let Some(window) = rate_limit.get(key).filter(|value| !value.is_null()) {
            candidates.push(window);
        }
    }
    if candidates.is_empty() {
        return Err("codex windows missing");
    }
    let chosen = candidates
        .iter()
        .copied()
        .find(|window| window.get("limit_window_seconds").and_then(Value::as_i64) == Some(604_800))
        .or_else(|| candidates.first().copied())
        .ok_or("codex windows missing")?;
    let used = chosen
        .get("used_percent")
        .and_then(Value::as_f64)
        .ok_or("bad codex percent")?;
    let remaining = used_to_remaining(used).ok_or("bad codex percent")?;
    let resets_at = codex_window_reset(chosen, now);
    let mut out = Map::new();
    out.insert(
        "weekly".into(),
        Window {
            used,
            remaining,
            resets_at,
        }
        .to_value(),
    );
    Ok(out)
}

pub fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for byte in input.bytes() {
        if byte == b'=' {
            break;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'_' => 62,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
            buffer &= if bits == 0 { 0 } else { (1 << bits) - 1 };
        }
    }
    Some(out)
}

pub fn codex_identity(token: &str) -> (Option<String>, Option<String>) {
    let Some(payload) = token.split('.').nth(1) else {
        return (None, None);
    };
    let Some(bytes) = b64url_decode(payload) else {
        return (None, None);
    };
    let Ok(claims) = serde_json::from_slice::<Value>(&bytes) else {
        return (None, None);
    };
    let Some(auth) = claims.get("https://api.openai.com/auth") else {
        return (None, None);
    };
    let account = auth
        .get("chatgpt_account_id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let residency = auth
        .get("chatgpt_data_residency")
        .or_else(|| auth.get("chatgpt_compute_residency"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    (account, residency)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn remaining_rounding() {
        assert_eq!(used_to_remaining(0.0), Some(100.0));
        assert_eq!(used_to_remaining(52.0), Some(48.0));
        assert_eq!(used_to_remaining(67.25), Some(32.75));
        assert_eq!(used_to_remaining(-1.0), None);
        assert_eq!(used_to_remaining(101.0), None);
        assert_eq!(used_to_remaining(f64::NAN), None);
    }

    #[test]
    fn go_parse() {
        let body = json!({"usage": {
            "rolling": {"percent": 52, "resetsAt": "2026-12-25T09:24:48.000Z"},
            "weekly": {"percent": 55, "resetsAt": "2026-12-28T00:00:00.000Z"},
            "monthly": {"percent": 79, "resetsAt": "2026-12-26T22:13:05.000Z"}
        }});
        let out = parse_go(&body).unwrap();
        assert_eq!(out["five_hour"]["used"], 52.0);
        assert_eq!(out["five_hour"]["remaining"], 48.0);
        assert_eq!(out["weekly"]["remaining"], 45.0);
        assert_eq!(out["monthly"]["used"], 79.0);
    }

    #[test]
    fn codex_parse_prefers_week() {
        let body = json!({"rate_limit": {
            "primary_window": {"used_percent": 10, "limit_window_seconds": 18000, "reset_after_seconds": 10},
            "secondary_window": {"used_percent": 67, "limit_window_seconds": 604800, "reset_at": 1798391548}
        }});
        let now = DateTime::<Utc>::from_timestamp(1_798_000_000, 0).unwrap();
        let out = parse_codex(&body, now).unwrap();
        assert_eq!(out["weekly"]["used"], 67.0);
        assert_eq!(out["weekly"]["remaining"], 33.0);
        assert_eq!(out["weekly"]["resets_at"], "2026-12-27T17:12:28Z");
    }

    #[test]
    fn jwt_identity() {
        let payload = serde_json::json!({
            "https://api.openai.com/auth": {
                "chatgpt_account_id": "acct-1",
                "chatgpt_data_residency": "us"
            }
        });
        // Minimal base64url encoder for the test payload.
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let bytes = serde_json::to_vec(&payload).unwrap();
        let mut encoded = String::new();
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = *chunk.get(1).unwrap_or(&0) as u32;
            let b2 = *chunk.get(2).unwrap_or(&0) as u32;
            let n = (b0 << 16) | (b1 << 8) | b2;
            encoded.push(ALPHABET[((n >> 18) & 63) as usize] as char);
            encoded.push(ALPHABET[((n >> 12) & 63) as usize] as char);
            if chunk.len() > 1 { encoded.push(ALPHABET[((n >> 6) & 63) as usize] as char); }
            if chunk.len() > 2 { encoded.push(ALPHABET[(n & 63) as usize] as char); }
        }
        let token = format!("x.{encoded}.y");
        assert_eq!(codex_identity(&token), (Some("acct-1".into()), Some("us".into())));
    }
}
