use std::sync::atomic::Ordering;

use rumqttc::QoS;

use crate::error::AppError;
use crate::state::AppState;

pub async fn publish_command(
    state: &AppState,
    device_id: &str,
    payload: &serde_json::Value,
) -> Result<(), AppError> {
    if !state.mqtt_connected.load(Ordering::SeqCst) {
        return Err(AppError::broker_unavailable(
            "MQTT broker is not connected",
        ));
    }
    let bytes = serde_json::to_vec(payload)
        .map_err(|err| AppError::internal(format!("command serialization failed: {err}")))?;
    let topic = format!("eai/devices/{device_id}/commands");
    state
        .mqtt
        .publish(topic, QoS::AtLeastOnce, false, bytes)
        .await
        .map_err(|err| {
            tracing::warn!(error = %err, device_id, "failed to publish command");
            AppError::broker_unavailable("MQTT broker is not connected")
        })
}
