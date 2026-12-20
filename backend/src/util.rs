use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;

use crate::error::AppError;

pub fn now_rfc3339() -> String {
    format_ts(Utc::now())
}

pub fn format_ts(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn parse_rfc3339(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Device IDs: `^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$`, never the reserved backend ID.
pub fn is_valid_device_id(value: &str) -> bool {
    if value.is_empty() || value.len() > 64 || value == "eai-backend" {
        return false;
    }
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Measurement names: `^[A-Za-z0-9_.-]{1,64}$`.
pub fn is_valid_measurement_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
}

/// Environment variable names: `^[A-Z][A-Z0-9_]{0,63}$`.
pub fn is_valid_env_var_name(value: &str) -> bool {
    if value.is_empty() || value.len() > 64 {
        return false;
    }
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first.is_ascii_uppercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

pub fn is_valid_http_url(value: &str) -> bool {
    if value.is_empty() || value.len() > 512 || value.chars().any(char::is_whitespace) {
        return false;
    }
    let rest = if let Some(rest) = value.strip_prefix("http://") {
        rest
    } else if let Some(rest) = value.strip_prefix("https://") {
        rest
    } else {
        return false;
    };
    !rest.is_empty()
}

#[derive(Debug, Serialize)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Serialize)]
pub struct Items<T> {
    pub items: Vec<T>,
}

pub fn bad_param(field: &str, message: &str) -> AppError {
    AppError::validation_details(
        "Request validation failed",
        vec![crate::error::FieldError::new(field, message)],
    )
}
