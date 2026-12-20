use std::sync::atomic::Ordering;
use std::time::Duration;

use rumqttc::QoS;
use serde_json::{json, Value};
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::error::AppError;
use crate::state::AppState;

const CONTROL_TOPIC: &str = "$CONTROL/dynamic-security/v1";
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);

fn role_name(device_id: &str) -> String {
    format!("device-{device_id}")
}

fn build_create_commands(device_id: &str, token: &str) -> Value {
    let role = role_name(device_id);
    let role_ref = role.as_str();
    let base = format!("eai/devices/{device_id}");
    let telemetry = format!("{base}/telemetry");
    let status = format!("{base}/status");
    let inference = format!("{base}/inference");
    let commands = format!("{base}/commands");

    json!({
        "commands": [
            { "command": "createClient", "username": device_id, "password": token, "clientid": device_id },
            { "command": "createRole", "rolename": role_ref },
            { "command": "addRoleACL", "rolename": role_ref, "acltype": "publishClientSend", "topic": telemetry, "allow": true },
            { "command": "addRoleACL", "rolename": role_ref, "acltype": "publishClientSend", "topic": status, "allow": true },
            { "command": "addRoleACL", "rolename": role_ref, "acltype": "publishClientSend", "topic": inference, "allow": true },
            { "command": "addRoleACL", "rolename": role_ref, "acltype": "subscribeLiteral", "topic": commands, "allow": true },
            { "command": "addRoleACL", "rolename": role_ref, "acltype": "publishClientReceive", "topic": commands, "allow": true },
            { "command": "addClientRole", "username": device_id, "rolename": role_ref }
        ]
    })
}

/// Provisions a broker account and per-device topic ACLs. Requires a connected
/// broker unless `MQTT_DEV_MODE` is enabled for local troubleshooting.
pub async fn provision_device(
    state: &AppState,
    device_id: &str,
    token: &str,
) -> Result<(), AppError> {
    if state.config.mqtt_dev_mode {
        tracing::warn!(
            device_id,
            "MQTT_DEV_MODE is enabled: skipping dynamic security provisioning"
        );
        return Ok(());
    }
    ensure_connected(state)?;

    let _guard = state.provision_lock.lock().await;

    // Remove leftover broker state first; "not found" errors are ignored.
    let delete_client = json!({
        "commands": [{ "command": "deleteClient", "username": device_id }]
    });
    let _ = send_control(state, &delete_client, true).await;
    let delete_role = json!({
        "commands": [{ "command": "deleteRole", "rolename": role_name(device_id) }]
    });
    let _ = send_control(state, &delete_role, true).await;

    let create = build_create_commands(device_id, token);
    send_control(state, &create, false).await?;
    tracing::info!(device_id, "MQTT broker credentials provisioned");
    Ok(())
}

pub async fn revoke_device(state: &AppState, device_id: &str) -> Result<(), AppError> {
    if state.config.mqtt_dev_mode {
        return Ok(());
    }
    ensure_connected(state)?;

    let _guard = state.provision_lock.lock().await;
    let revoke = json!({
        "commands": [
            { "command": "deleteClient", "username": device_id },
            { "command": "deleteRole", "rolename": role_name(device_id) }
        ]
    });
    send_control(state, &revoke, false).await?;
    tracing::info!(device_id, "MQTT broker credentials revoked");
    Ok(())
}

fn ensure_connected(state: &AppState) -> Result<(), AppError> {
    if state.mqtt_connected.load(Ordering::SeqCst) {
        Ok(())
    } else {
        Err(AppError::broker_unavailable(
            "MQTT broker is not connected",
        ))
    }
}

async fn send_control(
    state: &AppState,
    message: &Value,
    ignore_errors: bool,
) -> Result<(), AppError> {
    let (sender, receiver) = oneshot::channel();
    {
        let mut waiter = state.control_waiter.lock().await;
        *waiter = Some(sender);
    }

    let bytes = serde_json::to_vec(message)
        .map_err(|err| AppError::internal(format!("control message serialization failed: {err}")))?;

    if let Err(err) = state
        .mqtt
        .publish(CONTROL_TOPIC, QoS::AtLeastOnce, false, bytes)
        .await
    {
        state.control_waiter.lock().await.take();
        tracing::warn!(error = %err, "failed to publish dynamic security command");
        return Err(AppError::broker_unavailable(
            "MQTT broker provisioning failed",
        ));
    }

    let response = match timeout(RESPONSE_TIMEOUT, receiver).await {
        Ok(Ok(value)) => value,
        Ok(Err(_)) => {
            return Err(AppError::broker_unavailable(
                "MQTT broker provisioning failed",
            ))
        }
        Err(_) => {
            state.control_waiter.lock().await.take();
            return Err(AppError::broker_unavailable(
                "MQTT broker provisioning timed out",
            ));
        }
    };

    if ignore_errors {
        return Ok(());
    }
    check_response(&response)
}

fn check_response(response: &Value) -> Result<(), AppError> {
    if let Some(error) = response.get("error").and_then(Value::as_str) {
        tracing::warn!(error, "dynamic security command failed");
        return Err(AppError::broker_unavailable(
            "MQTT broker provisioning failed",
        ));
    }
    let Some(responses) = response.get("responses").and_then(Value::as_array) else {
        tracing::warn!("dynamic security response is missing 'responses'");
        return Err(AppError::broker_unavailable(
            "MQTT broker provisioning failed",
        ));
    };
    if responses.is_empty() {
        tracing::warn!("dynamic security response is empty");
        return Err(AppError::broker_unavailable(
            "MQTT broker provisioning failed",
        ));
    }
    for entry in responses {
        if let Some(error) = entry.get("error") {
            tracing::warn!(
                error = %error,
                command = entry
                    .get("command")
                    .and_then(|value| value.as_str())
                    .unwrap_or("?"),
                "dynamic security command failed"
            );
            return Err(AppError::broker_unavailable(
                "MQTT broker provisioning failed",
            ));
        }
    }
    Ok(())
}
