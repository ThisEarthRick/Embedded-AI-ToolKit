use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqlitePool};

use super::model::{AnomalyFilter, AnomalyItem};

const ANOMALY_COLUMNS: &str = "anomaly_id, device_id, measurement_name, input_value, score, \
     is_anomaly, inference_location, timestamp";

pub async fn insert(
    conn: &mut SqliteConnection,
    device_id: &str,
    measurement_name: &str,
    input_value: f64,
    score: f64,
    is_anomaly: bool,
    inference_location: &str,
    timestamp: &str,
) -> Result<i64, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO anomalies \
         (device_id, measurement_name, input_value, score, is_anomaly, inference_location, timestamp) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(device_id)
    .bind(measurement_name)
    .bind(input_value)
    .bind(score)
    .bind(is_anomaly)
    .bind(inference_location)
    .bind(timestamp)
    .execute(conn)
    .await?;
    Ok(result.last_insert_rowid())
}

pub async fn list(
    pool: &SqlitePool,
    filter: &AnomalyFilter,
) -> Result<Vec<AnomalyItem>, sqlx::Error> {
    let mut qb =
        QueryBuilder::<Sqlite>::new(format!("SELECT {ANOMALY_COLUMNS} FROM anomalies WHERE 1 = 1"));
    if let Some(device_id) = &filter.device_id {
        qb.push(" AND device_id = ").push_bind(device_id);
    }
    if let Some(measurement) = &filter.measurement_name {
        qb.push(" AND measurement_name = ")
            .push_bind(measurement);
    }
    if let Some(location) = &filter.location {
        qb.push(" AND inference_location = ")
            .push_bind(location);
    }
    if let Some(is_anomaly) = filter.is_anomaly {
        qb.push(" AND is_anomaly = ")
            .push_bind(if is_anomaly { 1 } else { 0 });
    }
    if let Some(from) = &filter.from {
        qb.push(" AND timestamp >= ").push_bind(from);
    }
    if let Some(to) = &filter.to {
        qb.push(" AND timestamp <= ").push_bind(to);
    }
    qb.push(" ORDER BY timestamp DESC, anomaly_id DESC");
    qb.push(" LIMIT ").push_bind(filter.limit);
    qb.push(" OFFSET ").push_bind(filter.offset);

    qb.build_query_as::<AnomalyItem>().fetch_all(pool).await
}

pub async fn recent(pool: &SqlitePool, limit: i64) -> Result<Vec<AnomalyItem>, sqlx::Error> {
    let sql = format!(
        "SELECT {ANOMALY_COLUMNS} FROM anomalies WHERE is_anomaly = 1 \
         ORDER BY timestamp DESC, anomaly_id DESC LIMIT ?"
    );
    sqlx::query_as::<_, AnomalyItem>(&sql)
        .bind(limit)
        .fetch_all(pool)
        .await
}
