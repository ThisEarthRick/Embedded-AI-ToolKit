use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AnomalyItem {
    pub anomaly_id: i64,
    pub device_id: String,
    pub measurement_name: String,
    pub input_value: f64,
    pub score: f64,
    pub is_anomaly: bool,
    pub inference_location: String,
    pub timestamp: String,
}

#[derive(Debug, Default)]
pub struct AnomalyFilter {
    pub device_id: Option<String>,
    pub measurement_name: Option<String>,
    pub location: Option<String>,
    pub is_anomaly: Option<bool>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: i64,
    pub offset: i64,
}
