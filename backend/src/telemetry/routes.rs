use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::Json;

use crate::error::AppError;
use crate::state::AppState;
use crate::telemetry::model::{TelemetryFilter, TelemetryItem};
use crate::telemetry::repo;
use crate::util;

pub async fn list(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<util::Paged<TelemetryItem>>, AppError> {
    let (from, to) = parse_time_range(&params)?;

    let order_asc = match params.get("order").map(String::as_str) {
        None | Some("desc") => false,
        Some("asc") => true,
        Some(_) => return Err(util::bad_param("order", "must be 'asc' or 'desc'")),
    };
    let limit = parse_bounded_int(&params, "limit", 500, 1, 5000)?;
    let offset = parse_bounded_int(&params, "offset", 0, 0, i64::MAX)?;

    let filter = TelemetryFilter {
        device_id: params.get("device_id").cloned(),
        measurement_name: params.get("measurement").cloned(),
        from,
        to,
        order_asc,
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
    Ok((
        from.map(util::format_ts),
        to.map(util::format_ts),
    ))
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
