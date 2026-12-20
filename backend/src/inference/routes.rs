use axum::extract::State;
use axum::Json;
use serde::Deserialize;

use crate::anomalies::model::AnomalyItem;
use crate::devices::repo as devices_repo;
use crate::error::{AppError, FieldError};
use crate::http::extract::ApiJson;
use crate::inference::provider::InferenceLocation;
use crate::inference::service;
use crate::state::AppState;
use crate::util;

#[derive(Debug, Deserialize)]
pub struct InferenceApiRequest {
    pub device_id: String,
    pub measurement_name: String,
    pub value: f64,
    pub location: Option<String>,
}

pub async fn run(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<InferenceApiRequest>,
) -> Result<Json<AnomalyItem>, AppError> {
    let mut details = Vec::new();

    if !util::is_valid_measurement_name(&request.measurement_name) {
        details.push(FieldError::new(
            "measurement_name",
            "must match ^[A-Za-z0-9_.-]{1,64}$",
        ));
    }
    if !request.value.is_finite() {
        details.push(FieldError::new("value", "must be a finite number"));
    }
    let location = match request.location.as_deref() {
        None => None,
        Some(raw) => match InferenceLocation::parse(raw) {
            Some(location) => Some(location),
            None => {
                details.push(FieldError::new(
                    "location",
                    "must be 'local', 'remote', or 'edge'",
                ));
                None
            }
        },
    };
    if !details.is_empty() {
        return Err(AppError::validation_details(
            "Request validation failed",
            details,
        ));
    }

    if devices_repo::find(&state.db, &request.device_id)
        .await?
        .is_none()
    {
        return Err(AppError::not_found(format!(
            "Device '{}' not found",
            request.device_id
        )));
    }

    if location == Some(InferenceLocation::Edge) {
        return Err(AppError::unprocessable(
            "Edge inference runs only on a device; use 'local' or 'remote'",
        ));
    }

    let result = service::run_manual_inference(
        &state,
        request.device_id,
        request.measurement_name,
        request.value,
        location,
    )
    .await?;
    Ok(Json(result))
}
