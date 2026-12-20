use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub anomaly_threshold: f64,
    pub anomaly_warmup_samples: i64,
    pub anomaly_window_size: i64,
    pub active_provider: String,
    pub device_offline_timeout_seconds: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            anomaly_threshold: 3.0,
            anomaly_warmup_samples: 20,
            anomaly_window_size: 100,
            active_provider: "local".to_string(),
            device_offline_timeout_seconds: 60,
        }
    }
}
