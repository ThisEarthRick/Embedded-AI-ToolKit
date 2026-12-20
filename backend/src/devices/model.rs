use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Device {
    pub device_id: String,
    pub name: String,
    pub device_type: String,
    pub platform: String,
    pub firmware_version: Option<String>,
    pub created_at: String,
    pub last_seen: Option<String>,
    pub status: String,
}
