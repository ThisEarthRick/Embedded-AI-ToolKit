use chrono::{Duration, Utc};
use serde_json::Value;

use crate::anomalies::model::AnomalyItem;
use crate::anomalies::repo as anomalies_repo;
use crate::devices::model::Device;
use crate::devices::repo as devices_repo;
use crate::inference::remote::RemoteJob;
use crate::realtime::events::ServerEvent;
use crate::settings::repo as settings_repo;
use crate::state::AppState;
use crate::telemetry::model::TelemetryItem;
use crate::telemetry::repo as telemetry_repo;
use crate::util;

const MAX_PAYLOAD_BYTES: usize = 16 * 1024;
const MAX_MEASUREMENTS: usize = 32;
const MAX_FUTURE_SKEW_MINUTES: i64 = 5;

fn warn_invalid(device_id: &str, kind: &str, reason: &str) {
    tracing::warn!(device_id, topic_kind = kind, reason, "dropping invalid MQTT message");
}

fn parse_object(
    payload: &[u8],
    topic_device_id: &str,
    kind: &str,
) -> Option<serde_json::Map<String, Value>> {
    if payload.len() > MAX_PAYLOAD_BYTES {
        warn_invalid(topic_device_id, kind, "payload exceeds 16 KiB");
        return None;
    }
    let value: Value = match serde_json::from_slice(payload) {
        Ok(value) => value,
        Err(_) => {
            warn_invalid(topic_device_id, kind, "payload is not valid JSON");
            return None;
        }
    };
    let Value::Object(object) = value else {
        warn_invalid(topic_device_id, kind, "payload is not a JSON object");
        return None;
    };
    match object.get("device_id").and_then(Value::as_str) {
        Some(id) if id == topic_device_id => Some(object),
        Some(_) => {
            warn_invalid(topic_device_id, kind, "payload device_id does not match topic");
            None
        }
        None => {
            warn_invalid(topic_device_id, kind, "missing or invalid device_id");
            None
        }
    }
}

fn validate_timestamp(raw: Option<&Value>) -> Option<String> {
    let raw = raw?.as_str()?;
    let parsed = util::parse_rfc3339(raw)?;
    if parsed > Utc::now() + Duration::minutes(MAX_FUTURE_SKEW_MINUTES) {
        return None;
    }
    Some(util::format_ts(parsed))
}

async fn find_device(state: &AppState, device_id: &str, kind: &str) -> Option<Device> {
    match devices_repo::find(&state.db, device_id).await {
        Ok(Some(device)) => Some(device),
        Ok(None) => {
            warn_invalid(device_id, kind, "device is not registered");
            None
        }
        Err(err) => {
            tracing::error!(error = %err, device_id, "device lookup failed");
            None
        }
    }
}

pub async fn handle_telemetry(state: &AppState, topic_device_id: &str, payload: &[u8]) {
    let Some(object) = parse_object(payload, topic_device_id, "telemetry") else {
        return;
    };
    let Some(timestamp) = validate_timestamp(object.get("timestamp")) else {
        warn_invalid(topic_device_id, "telemetry", "invalid or future timestamp");
        return;
    };
    let Some(Value::Object(measurements)) = object.get("measurements") else {
        warn_invalid(topic_device_id, "telemetry", "missing or invalid measurements");
        return;
    };
    if measurements.is_empty() || measurements.len() > MAX_MEASUREMENTS {
        warn_invalid(
            topic_device_id,
            "telemetry",
            "measurements must contain 1 to 32 entries",
        );
        return;
    }

    let mut parsed: Vec<(String, f64)> = Vec::with_capacity(measurements.len());
    for (name, raw) in measurements {
        if !util::is_valid_measurement_name(name) {
            warn_invalid(topic_device_id, "telemetry", "invalid measurement name");
            return;
        }
        let Some(value) = raw.as_f64().filter(|value| value.is_finite()) else {
            warn_invalid(
                topic_device_id,
                "telemetry",
                "measurement value must be a finite number",
            );
            return;
        };
        parsed.push((name.clone(), value));
    }

    let Some(device) = find_device(state, topic_device_id, "telemetry").await else {
        return;
    };
    let settings = match settings_repo::load(&state.db).await {
        Ok(settings) => settings,
        Err(err) => {
            tracing::error!(error = %err, "failed to load settings");
            return;
        }
    };

    let received_at = util::now_rfc3339();
    let status_changed = device.status != "online";

    // Local detection runs inline in arrival order. The mutex is held only for
    // this short CPU section so the future stays Send.
    let local_results: Vec<Option<(f64, bool)>> = if settings.active_provider == "local" {
        let mut detector = state
            .detector
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        parsed
            .iter()
            .map(|(name, value)| {
                Some(detector.evaluate_and_record(topic_device_id, name, *value))
            })
            .collect()
    } else {
        vec![None; parsed.len()]
    };

    let mut tx = match state.db.begin().await {
        Ok(tx) => tx,
        Err(err) => {
            tracing::error!(error = %err, "failed to start telemetry transaction");
            return;
        }
    };

    let mut telemetry_rows: Vec<TelemetryItem> = Vec::with_capacity(parsed.len());
    for (name, value) in &parsed {
        match telemetry_repo::insert_tx(
            &mut tx,
            topic_device_id,
            name,
            *value,
            &timestamp,
            &received_at,
        )
        .await
        {
            Ok(telemetry_id) => telemetry_rows.push(TelemetryItem {
                telemetry_id,
                device_id: topic_device_id.to_string(),
                measurement_name: name.clone(),
                value: *value,
                timestamp: timestamp.clone(),
                received_at: received_at.clone(),
            }),
            Err(err) => {
                tracing::error!(error = %err, "telemetry insert failed");
                return;
            }
        }
    }

    if let Err(err) = sqlx::query(
        "UPDATE devices SET last_seen = ?, status = 'online' WHERE device_id = ?",
    )
    .bind(&received_at)
    .bind(topic_device_id)
    .execute(&mut *tx)
    .await
    {
        tracing::error!(error = %err, "device activity update failed");
        return;
    }

    let mut anomaly_items: Vec<AnomalyItem> = Vec::new();
    for (index, row) in telemetry_rows.iter().enumerate() {
        let Some((score, is_anomaly)) = local_results[index] else {
            continue;
        };
        match anomalies_repo::insert(
            &mut tx,
            &row.device_id,
            &row.measurement_name,
            row.value,
            score,
            is_anomaly,
            "local",
            &row.timestamp,
        )
        .await
        {
            Ok(anomaly_id) => anomaly_items.push(AnomalyItem {
                anomaly_id,
                device_id: row.device_id.clone(),
                measurement_name: row.measurement_name.clone(),
                input_value: row.value,
                score,
                is_anomaly,
                inference_location: "local".to_string(),
                timestamp: row.timestamp.clone(),
            }),
            Err(err) => {
                tracing::error!(error = %err, "anomaly insert failed");
                return;
            }
        }
    }

    if let Err(err) = tx.commit().await {
        tracing::error!(error = %err, "telemetry commit failed");
        return;
    }

    for row in &telemetry_rows {
        let _ = state.events.send(ServerEvent::Telemetry(row.clone()));
    }
    if status_changed {
        let mut updated = device;
        updated.status = "online".to_string();
        updated.last_seen = Some(received_at.clone());
        let _ = state.events.send(ServerEvent::DeviceStatus(updated));
    }
    for item in &anomaly_items {
        let _ = state.events.send(ServerEvent::Anomaly(item.clone()));
    }

    if settings.active_provider == "remote" {
        for row in &telemetry_rows {
            let job = RemoteJob {
                device_id: row.device_id.clone(),
                measurement_name: row.measurement_name.clone(),
                value: row.value,
                timestamp: util::parse_rfc3339(&row.timestamp).unwrap_or_else(Utc::now),
            };
            match state.remote_tx.try_send(job) {
                Ok(()) => {}
                Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                    tracing::warn!(
                        device_id = topic_device_id,
                        "remote inference queue is full; skipping job"
                    );
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                    tracing::warn!(
                        device_id = topic_device_id,
                        "remote inference queue is closed; skipping job"
                    );
                }
            }
        }
    }
}

pub async fn handle_status(state: &AppState, topic_device_id: &str, payload: &[u8]) {
    let Some(object) = parse_object(payload, topic_device_id, "status") else {
        return;
    };
    let Some(status) = object
        .get("status")
        .and_then(Value::as_str)
        .filter(|value| *value == "online" || *value == "offline")
    else {
        warn_invalid(topic_device_id, "status", "status must be 'online' or 'offline'");
        return;
    };
    if validate_timestamp(object.get("timestamp")).is_none() {
        warn_invalid(topic_device_id, "status", "invalid or future timestamp");
        return;
    }
    let firmware_version = match object.get("firmware_version") {
        None => None,
        Some(Value::String(value))
            if !value.is_empty() && value.chars().count() <= 64 =>
        {
            Some(value.clone())
        }
        Some(_) => {
            warn_invalid(topic_device_id, "status", "invalid firmware_version");
            return;
        }
    };

    let Some(device) = find_device(state, topic_device_id, "status").await else {
        return;
    };

    let received_at = util::now_rfc3339();
    let new_firmware = firmware_version.or(device.firmware_version.clone());

    if let Err(err) = sqlx::query(
        "UPDATE devices SET status = ?, last_seen = ?, firmware_version = ? WHERE device_id = ?",
    )
    .bind(status)
    .bind(&received_at)
    .bind(&new_firmware)
    .bind(topic_device_id)
    .execute(&state.db)
    .await
    {
        tracing::error!(error = %err, "device status update failed");
        return;
    }

    let mut updated = device;
    updated.status = status.to_string();
    updated.last_seen = Some(received_at);
    updated.firmware_version = new_firmware;
    let _ = state.events.send(ServerEvent::DeviceStatus(updated));
}

pub async fn handle_edge_inference(state: &AppState, topic_device_id: &str, payload: &[u8]) {
    let Some(object) = parse_object(payload, topic_device_id, "inference") else {
        return;
    };
    let Some(measurement) = object
        .get("measurement_name")
        .and_then(Value::as_str)
        .filter(|name| util::is_valid_measurement_name(name))
    else {
        warn_invalid(topic_device_id, "inference", "invalid measurement_name");
        return;
    };
    let Some(input_value) = object
        .get("input_value")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
    else {
        warn_invalid(topic_device_id, "inference", "invalid input_value");
        return;
    };
    let Some(score) = object
        .get("score")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
    else {
        warn_invalid(topic_device_id, "inference", "invalid score");
        return;
    };
    let Some(is_anomaly) = object.get("is_anomaly").and_then(Value::as_bool) else {
        warn_invalid(topic_device_id, "inference", "invalid is_anomaly");
        return;
    };
    if object.get("inference_location").and_then(Value::as_str) != Some("edge") {
        warn_invalid(
            topic_device_id,
            "inference",
            "inference_location must be 'edge' on this topic",
        );
        return;
    }
    let Some(timestamp) = validate_timestamp(object.get("timestamp")) else {
        warn_invalid(topic_device_id, "inference", "invalid or future timestamp");
        return;
    };

    let Some(device) = find_device(state, topic_device_id, "inference").await else {
        return;
    };

    let received_at = util::now_rfc3339();
    let status_changed = device.status != "online";

    let mut tx = match state.db.begin().await {
        Ok(tx) => tx,
        Err(err) => {
            tracing::error!(error = %err, "failed to start edge inference transaction");
            return;
        }
    };
    let anomaly_id = match anomalies_repo::insert(
        &mut tx,
        topic_device_id,
        measurement,
        input_value,
        score,
        is_anomaly,
        "edge",
        &timestamp,
    )
    .await
    {
        Ok(id) => id,
        Err(err) => {
            tracing::error!(error = %err, "edge inference insert failed");
            return;
        }
    };
    if let Err(err) = sqlx::query(
        "UPDATE devices SET last_seen = ?, status = 'online' WHERE device_id = ?",
    )
    .bind(&received_at)
    .bind(topic_device_id)
    .execute(&mut *tx)
    .await
    {
        tracing::error!(error = %err, "device activity update failed");
        return;
    }
    if let Err(err) = tx.commit().await {
        tracing::error!(error = %err, "edge inference commit failed");
        return;
    }

    let item = AnomalyItem {
        anomaly_id,
        device_id: topic_device_id.to_string(),
        measurement_name: measurement.to_string(),
        input_value,
        score,
        is_anomaly,
        inference_location: "edge".to_string(),
        timestamp,
    };
    let _ = state.events.send(ServerEvent::Anomaly(item));

    if status_changed {
        let mut updated = device;
        updated.status = "online".to_string();
        updated.last_seen = Some(received_at);
        let _ = state.events.send(ServerEvent::DeviceStatus(updated));
    }
}
