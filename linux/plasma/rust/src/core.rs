use chrono::DateTime;
use serde_json::{Map, Value};

pub const GO_URL: &str = "https://opencode.ai/zen/go/v1/usage";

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

fn window_from_percent(
    percent: Option<&Value>,
    resets_at: Option<&Value>,
) -> Result<Option<Window>, &'static str> {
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
    fn go_missing_windows() {
        assert!(parse_go(&json!({"usage": {}})).is_err());
        assert!(parse_go(&json!({})).is_err());
    }
}
