use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::Json;

use crate::anomalies::model::{AnomalyFilter, AnomalyItem};
use crate::anomalies::repo;
use crate::error::AppError;
use crate::state::AppState;
use crate::util;

pub async fn list(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<util::Paged<AnomalyItem>>, AppError> {
    let (from, to) = parse_time_range(&params)?;

    let location = match params.get("location").map(String::as_str) {
        None => None,
        Some(value @ ("edge" | "local" | "remote")) => Some(value.to_string()),
        Some(_) => {
            return Err(util::bad_param(
                "location",
                "must be 'edge', 'local', or 'remote'",
            ))
        }
    };
    let is_anomaly = match params.get("is_anomaly").map(String::as_str) {
        None => None,
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => return Err(util::bad_param("is_anomaly", "must be 'true' or 'false'")),
    };
    let limit = parse_bounded_int(&params, "limit", 100, 1, 1000)?;
    let offset = parse_bounded_int(&params, "offset", 0, 0, i64::MAX)?;

    let filter = AnomalyFilter {
        device_id: params.get("device_id").cloned(),
        measurement_name: params.get("measurement").cloned(),
        location,
        is_anomaly,
        from,
        to,
        limit,
        offset,
    };
    let items = repo::list(&state.db, &filter).await?;
    Ok(Json(util::Paged {
        items,
        limit,
        offset,
    }))
}

fn parse_time_range(
    params: &HashMap<String, String>,
) -> Result<(Option<String>, Option<String>), AppError> {
    let from = match params.get("from") {
        None => None,
        Some(raw) => Some(
            util::parse_rfc3339(raw)
                .ok_or_else(|| util::bad_param("from", "must be an RFC 3339 timestamp"))?,
        ),
    };
    let to = match params.get("to") {
        None => None,
        Some(raw) => Some(
            util::parse_rfc3339(raw)
                .ok_or_else(|| util::bad_param("to", "must be an RFC 3339 timestamp"))?,
        ),
    };
    if let (Some(from), Some(to)) = (&from, &to) {
        if from > to {
            return Err(util::bad_param(
                "from",
                "must not be later than 'to'",
            ));
        }
    }
    Ok((from.map(util::format_ts), to.map(util::format_ts)))
}

fn parse_bounded_int(
    params: &HashMap<String, String>,
    field: &str,
    default: i64,
    min: i64,
    max: i64,
) -> Result<i64, AppError> {
    match params.get(field) {
        None => Ok(default),
        Some(raw) => {
            let value: i64 = raw
                .parse()
                .map_err(|_| util::bad_param(field, "must be an integer"))?;
            if value < min || value > max {
                return Err(util::bad_param(
                    field,
                    &format!("must be between {min} and {max}"),
                ));
            }
            Ok(value)
        }
    }
}
