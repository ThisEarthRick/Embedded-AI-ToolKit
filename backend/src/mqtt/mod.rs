pub mod inbox;
pub mod provisioning;
pub mod publisher;

use std::sync::atomic::Ordering;
use std::time::Duration;

use rumqttc::{AsyncClient, Event, EventLoop, MqttOptions, Packet, QoS};

use crate::config::Config;
use crate::state::AppState;

pub fn build_client(config: &Config) -> (AsyncClient, EventLoop) {
    let mut options = MqttOptions::new(
        "eai-backend",
        config.mqtt_host.clone(),
        config.mqtt_port,
    );
    options.set_keep_alive(Duration::from_secs(30));
    options.set_clean_session(false);
    if !config.mqtt_dev_mode {
        options.set_credentials(config.mqtt_username.clone(), config.mqtt_password.clone());
    }
    AsyncClient::new(options, 100)
}

pub fn spawn_eventloop(mut eventloop: EventLoop, state: AppState) {
    tokio::spawn(async move {
        let mut backoff = Duration::from_secs(1);
        let topics = [
            "eai/devices/+/telemetry",
            "eai/devices/+/status",
            "eai/devices/+/inference",
            "$CONTROL/dynamic-security/v1/response",
        ];

        loop {
            match eventloop.poll().await {
                Ok(Event::Incoming(Packet::ConnAck(_))) => {
                    state.mqtt_connected.store(true, Ordering::SeqCst);
                    backoff = Duration::from_secs(1);
                    tracing::info!("MQTT connected");
                    for topic in topics.iter() {
                        if let Err(err) = state.mqtt.subscribe(*topic, QoS::AtLeastOnce).await {
                            tracing::warn!(error = %err, topic, "MQTT subscribe failed");
                        }
                    }
                }
                Ok(Event::Incoming(Packet::Publish(publish))) => {
                    handle_publish(&state, &publish.topic, &publish.payload).await;
                }
                Ok(_) => {}
                Err(err) => {
                    let was_connected = state.mqtt_connected.swap(false, Ordering::SeqCst);
                    if was_connected {
                        tracing::warn!(error = %err, "MQTT connection lost");
                    } else {
                        tracing::debug!(error = %err, "MQTT connection attempt failed");
                    }
                    tokio::time::sleep(backoff).await;
                    backoff = (backoff * 2).min(Duration::from_secs(30));
                }
            }
        }
    });
}

async fn handle_publish(state: &AppState, topic: &str, payload: &[u8]) {
    if topic == "$CONTROL/dynamic-security/v1/response" {
        match serde_json::from_slice::<serde_json::Value>(payload) {
            Ok(value) => {
                let waiter = state.control_waiter.lock().await.take();
                if let Some(sender) = waiter {
                    let _ = sender.send(value);
                } else {
                    tracing::debug!("unexpected dynamic security response");
                }
            }
            Err(err) => tracing::warn!(error = %err, "invalid dynamic security response"),
        }
        return;
    }

    let Some(rest) = topic.strip_prefix("eai/devices/") else {
        return;
    };
    let mut parts = rest.split('/');
    let (Some(device_id), Some(kind)) = (parts.next(), parts.next()) else {
        return;
    };
    if parts.next().is_some() {
        return;
    }

    match kind {
        "telemetry" => inbox::handle_telemetry(state, device_id, payload).await,
        "status" => inbox::handle_status(state, device_id, payload).await,
        "inference" => inbox::handle_edge_inference(state, device_id, payload).await,
        _ => {}
    }
}
