use serde_json::{json, Value};

use crate::anomalies::model::AnomalyItem;
use crate::devices::model::Device;
use crate::telemetry::model::TelemetryItem;

#[derive(Debug, Clone)]
pub enum ServerEvent {
    Telemetry(TelemetryItem),
    DeviceStatus(Device),
    Anomaly(AnomalyItem),
    DeviceDeleted { device_id: String },
    Resync,
}

impl ServerEvent {
    pub fn to_frame(&self) -> Value {
        match self {
            ServerEvent::Telemetry(item) => json!({ "type": "telemetry", "data": item }),
            ServerEvent::DeviceStatus(device) => json!({ "type": "device_status", "data": device }),
            ServerEvent::Anomaly(item) => json!({ "type": "anomaly", "data": item }),
            ServerEvent::DeviceDeleted { device_id } => {
                json!({ "type": "device_deleted", "data": { "device_id": device_id } })
            }
            ServerEvent::Resync => json!({ "type": "resync", "data": {} }),
        }
    }
}
