use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqlitePool};

use super::model::{TelemetryFilter, TelemetryItem};

pub async fn insert_tx(
    conn: &mut SqliteConnection,
    device_id: &str,
    measurement_name: &str,
    value: f64,
    timestamp: &str,
    received_at: &str,
) -> Result<i64, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO telemetry (device_id, measurement_name, value, timestamp, received_at) \
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(device_id)
    .bind(measurement_name)
    .bind(value)
    .bind(timestamp)
    .bind(received_at)
    .execute(conn)
    .await?;
    Ok(result.last_insert_rowid())
}

pub async fn list(
    pool: &SqlitePool,
    filter: &TelemetryFilter,
) -> Result<Vec<TelemetryItem>, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT telemetry_id, device_id, measurement_name, value, timestamp, received_at \
         FROM telemetry WHERE 1 = 1",
    );
    if let Some(device_id) = &filter.device_id {
        qb.push(" AND device_id = ").push_bind(device_id);
    }
    if let Some(measurement) = &filter.measurement_name {
        qb.push(" AND measurement_name = ").push_bind(measurement);
    }
    if let Some(from) = &filter.from {
        qb.push(" AND timestamp >= ").push_bind(from);
    }
    if let Some(to) = &filter.to {
        qb.push(" AND timestamp <= ").push_bind(to);
    }
    let direction = if filter.order_asc { "ASC" } else { "DESC" };
    qb.push(" ORDER BY timestamp ")
        .push(direction)
        .push(", telemetry_id ")
        .push(direction);
    qb.push(" LIMIT ").push_bind(filter.limit);
    qb.push(" OFFSET ").push_bind(filter.offset);

    qb.build_query_as::<TelemetryItem>().fetch_all(pool).await
}

pub async fn count(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM telemetry")
        .fetch_one(pool)
        .await
}
