use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::devices::credentials::{generate_token, hash_token};
use crate::devices::model::Device;
use crate::devices::repo;
use crate::error::{AppError, FieldError};
use crate::http::extract::ApiJson;
use crate::mqtt::{provisioning, publisher};
use crate::state::AppState;
use crate::util;

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub device_id: String,
    pub name: String,
    pub device_type: String,
    pub platform: String,
    #[serde(default)]
    pub firmware_version: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RegisterResponse {
    pub device: Device,
    pub credential: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CommandMessage {
    pub command_id: String,
    pub name: String,
    pub params: Value,
    pub timestamp: String,
}

#[derive(Debug, Deserialize)]
pub struct CommandRequest {
    pub name: String,
    #[serde(default)]
    pub params: Option<Value>,
}

pub async fn register(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<RegisterRequest>,
) -> Result<(StatusCode, Json<RegisterResponse>), AppError> {
    let mut details = Vec::new();

    if !util::is_valid_device_id(&request.device_id) {
        details.push(FieldError::new(
            "device_id",
            "must match ^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$ and must not be 'eai-backend'",
        ));
    }
    let name_len = request.name.chars().count();
    if name_len == 0 || name_len > 128 {
        details.push(FieldError::new("name", "must be 1 to 128 characters"));
    }
    if !matches!(
        request.device_type.as_str(),
        "microcontroller" | "linux" | "simulator"
    ) {
        details.push(FieldError::new(
            "device_type",
            "must be 'microcontroller', 'linux', or 'simulator'",
        ));
    }
    let platform_len = request.platform.chars().count();
    if platform_len == 0 || platform_len > 64 {
        details.push(FieldError::new("platform", "must be 1 to 64 characters"));
    }
    if let Some(firmware) = &request.firmware_version {
        let len = firmware.chars().count();
        if len == 0 || len > 64 {
            details.push(FieldError::new(
                "firmware_version",
                "must be 1 to 64 characters when provided",
            ));
        }
    }

    if !details.is_empty() {
        return Err(AppError::validation_details(
            "Request validation failed",
            details,
        ));
    }

    if repo::exists(&state.db, &request.device_id).await? {
        return Err(AppError::conflict(format!(
            "Device '{}' already exists",
            request.device_id
        )));
    }

    let token = generate_token();
    provisioning::provision_device(&state, &request.device_id, &token).await?;

    let device = Device {
        device_id: request.device_id,
        name: request.name,
        device_type: request.device_type,
        platform: request.platform,
        firmware_version: request.firmware_version,
        created_at: util::now_rfc3339(),
        last_seen: None,
        status: "offline".to_string(),
    };
    let credential_hash = hash_token(&token);

    if let Err(err) = repo::insert(&state.db, &device, &credential_hash).await {
        tracing::error!(error = %err, device_id = %device.device_id, "device insert failed after broker provisioning");
        if let Err(cleanup_err) = provisioning::revoke_device(&state, &device.device_id).await {
            tracing::warn!(error = %cleanup_err, device_id = %device.device_id, "broker cleanup failed");
        }
        return Err(AppError::from(err));
    }

    Ok((
        StatusCode::CREATED,
        Json(RegisterResponse {
            device,
            credential: token,
        }),
    ))
}

pub async fn list(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<util::Items<Device>>, AppError> {
    let status = match params.get("status") {
        None => None,
        Some(raw) if raw == "online" || raw == "offline" => Some(raw.as_str()),
        Some(_) => return Err(util::bad_param("status", "must be 'online' or 'offline'")),
    };
    let items = repo::list(&state.db, status).await?;
    Ok(Json(util::Items { items }))
}

pub async fn get_one(
    State(state): State<AppState>,
    Path(device_id): Path<String>,
) -> Result<Json<Device>, AppError> {
    match repo::find(&state.db, &device_id).await? {
        Some(device) => Ok(Json(device)),
        None => Err(AppError::not_found(format!(
            "Device '{device_id}' not found"
        ))),
    }
}

pub async fn delete_device(
    State(state): State<AppState>,
    Path(device_id): Path<String>,
) -> Result<StatusCode, AppError> {
    if repo::find(&state.db, &device_id).await?.is_none() {
        return Err(AppError::not_found(format!(
            "Device '{device_id}' not found"
        )));
    }

    provisioning::revoke_device(&state, &device_id).await?;

    let affected = repo::delete(&state.db, &device_id).await?;
    if affected == 0 {
        return Err(AppError::not_found(format!(
            "Device '{device_id}' not found"
        )));
    }

    if let Ok(mut detector) = state.detector.lock() {
        detector.drop_device(&device_id);
    }
    let _ = state
        .events
        .send(crate::realtime::events::ServerEvent::DeviceDeleted {
            device_id: device_id.clone(),
        });

    Ok(StatusCode::NO_CONTENT)
}

pub async fn send_command(
    State(state): State<AppState>,
    Path(device_id): Path<String>,
    ApiJson(request): ApiJson<CommandRequest>,
) -> Result<(StatusCode, Json<CommandMessage>), AppError> {
    if repo::find(&state.db, &device_id).await?.is_none() {
        return Err(AppError::not_found(format!(
            "Device '{device_id}' not found"
        )));
    }

    let params = validate_command(&request.name, request.params)?;

    let message = CommandMessage {
        command_id: uuid::Uuid::new_v4().to_string(),
        name: request.name,
        params,
        timestamp: util::now_rfc3339(),
    };

    let payload = serde_json::to_value(&message)
        .map_err(|err| AppError::internal(format!("command serialization failed: {err}")))?;
    publisher::publish_command(&state, &device_id, &payload).await?;

    Ok((StatusCode::ACCEPTED, Json(message)))
}

fn validate_command(name: &str, params: Option<Value>) -> Result<Value, AppError> {
    let params = match params {
        Some(Value::Object(map)) => map,
        Some(_) => {
            return Err(util::bad_param("params", "must be a JSON object"));
        }
        None => return Err(util::bad_param("params", "is required")),
    };

    let mut details: Vec<FieldError> = Vec::new();

    match name {
        "set_interval" => {
            for key in params.keys() {
                if key != "interval_ms" {
                    details.push(FieldError::new(
                        format!("params.{key}"),
                        "unknown field for command 'set_interval'",
                    ));
                }
            }
            match params.get("interval_ms").and_then(Value::as_i64) {
                Some(ms) if (100..=60000).contains(&ms) => {}
                Some(_) => details.push(FieldError::new(
                    "params.interval_ms",
                    "must be an integer between 100 and 60000",
                )),
                None => details.push(FieldError::new(
                    "params.interval_ms",
                    "is required and must be an integer between 100 and 60000",
                )),
            }
        }
        "set_edge_inference" => {
            for key in params.keys() {
                if key != "enabled" {
                    details.push(FieldError::new(
                        format!("params.{key}"),
                        "unknown field for command 'set_edge_inference'",
                    ));
                }
            }
            if !matches!(params.get("enabled"), Some(Value::Bool(_))) {
                details.push(FieldError::new(
                    "params.enabled",
                    "is required and must be a boolean",
                ));
            }
        }
        "inject_anomaly" => {
            for key in params.keys() {
                if key != "measurement" && key != "value" {
                    details.push(FieldError::new(
                        format!("params.{key}"),
                        "unknown field for command 'inject_anomaly'",
                    ));
                }
            }
            match params.get("measurement").and_then(Value::as_str) {
                Some(measurement) if util::is_valid_measurement_name(measurement) => {}
                _ => details.push(FieldError::new(
                    "params.measurement",
                    "is required and must be a valid measurement name",
                )),
            }
            match params.get("value").and_then(Value::as_f64) {
                Some(value) if value.is_finite() => {}
                _ => details.push(FieldError::new(
                    "params.value",
                    "is required and must be a finite number",
                )),
            }
        }
        _ => {
            details.push(FieldError::new(
                "name",
                "must be one of 'set_interval', 'set_edge_inference', 'inject_anomaly'",
            ));
        }
    }

    if !details.is_empty() {
        return Err(AppError::validation_details(
            "Request validation failed",
            details,
        ));
    }

    Ok(Value::Object(params))
}
