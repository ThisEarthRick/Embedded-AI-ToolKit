use sqlx::SqlitePool;

use crate::error::AppError;
use crate::util;

use super::model::Settings;

pub async fn load(pool: &SqlitePool) -> Result<Settings, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await?;
    let mut settings = Settings::default();
    for (key, value) in rows {
        match key.as_str() {
            "anomaly_threshold" => {
                settings.anomaly_threshold = serde_json::from_str(&value).map_err(|err| {
                    AppError::internal(format!("invalid setting '{key}': {err}"))
                })?
            }
            "anomaly_warmup_samples" => {
                settings.anomaly_warmup_samples = serde_json::from_str(&value).map_err(|err| {
                    AppError::internal(format!("invalid setting '{key}': {err}"))
                })?
            }
            "anomaly_window_size" => {
                settings.anomaly_window_size = serde_json::from_str(&value).map_err(|err| {
                    AppError::internal(format!("invalid setting '{key}': {err}"))
                })?
            }
            "active_provider" => {
                settings.active_provider = serde_json::from_str(&value).map_err(|err| {
                    AppError::internal(format!("invalid setting '{key}': {err}"))
                })?
            }
            "device_offline_timeout_seconds" => {
                settings.device_offline_timeout_seconds =
                    serde_json::from_str(&value).map_err(|err| {
                        AppError::internal(format!("invalid setting '{key}': {err}"))
                    })?
            }
            _ => {}
        }
    }
    Ok(settings)
}

fn encode<T: serde::Serialize>(value: &T) -> Result<String, AppError> {
    serde_json::to_string(value)
        .map_err(|err| AppError::internal(format!("setting serialization failed: {err}")))
}

pub async fn save(pool: &SqlitePool, settings: &Settings) -> Result<(), AppError> {
    let now = util::now_rfc3339();
    let entries = [
        ("anomaly_threshold", encode(&settings.anomaly_threshold)?),
        (
            "anomaly_warmup_samples",
            encode(&settings.anomaly_warmup_samples)?,
        ),
        (
            "anomaly_window_size",
            encode(&settings.anomaly_window_size)?,
        ),
        ("active_provider", encode(&settings.active_provider)?),
        (
            "device_offline_timeout_seconds",
            encode(&settings.device_offline_timeout_seconds)?,
        ),
    ];

    let mut tx = pool.begin().await?;
    for (key, value) in entries {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(value)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
