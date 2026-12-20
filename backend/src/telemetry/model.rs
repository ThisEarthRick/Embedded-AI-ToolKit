use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TelemetryItem {
    pub telemetry_id: i64,
    pub device_id: String,
    pub measurement_name: String,
    pub value: f64,
    pub timestamp: String,
    pub received_at: String,
}

#[derive(Debug, Default)]
pub struct TelemetryFilter {
    pub device_id: Option<String>,
    pub measurement_name: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub order_asc: bool,
    pub limit: i64,
    pub offset: i64,
}
