use serde::Serialize;
use sqlx::SqlitePool;

use crate::anomalies::model::AnomalyItem;
use crate::anomalies::repo as anomalies_repo;
use crate::telemetry;

#[derive(Debug, Serialize)]
pub struct Overview {
    pub total_devices: i64,
    pub online_devices: i64,
    pub offline_devices: i64,
    pub total_measurements: i64,
    pub recent_anomalies: Vec<AnomalyItem>,
}

pub async fn load(pool: &SqlitePool) -> Result<Overview, sqlx::Error> {
    let total_devices: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM devices")
        .fetch_one(pool)
        .await?;
    let online_devices: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE status = 'online'")
            .fetch_one(pool)
            .await?;
    let total_measurements = telemetry::repo::count(pool).await?;
    let recent_anomalies = anomalies_repo::recent(pool, 10).await?;

    Ok(Overview {
        total_devices,
        online_devices,
        offline_devices: total_devices - online_devices,
        total_measurements,
        recent_anomalies,
    })
}
