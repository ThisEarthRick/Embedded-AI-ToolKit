use sqlx::SqlitePool;

use super::model::Device;

const DEVICE_COLUMNS: &str =
    "device_id, name, device_type, platform, firmware_version, created_at, last_seen, status";

pub async fn exists(pool: &SqlitePool, device_id: &str) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE device_id = ?")
        .bind(device_id)
        .fetch_one(pool)
        .await?;
    Ok(count > 0)
}

pub async fn find(pool: &SqlitePool, device_id: &str) -> Result<Option<Device>, sqlx::Error> {
    let sql = format!("SELECT {DEVICE_COLUMNS} FROM devices WHERE device_id = ?");
    sqlx::query_as::<_, Device>(&sql)
        .bind(device_id)
        .fetch_optional(pool)
        .await
}

pub async fn list(pool: &SqlitePool, status: Option<&str>) -> Result<Vec<Device>, sqlx::Error> {
    match status {
        Some(status) => {
            let sql = format!(
                "SELECT {DEVICE_COLUMNS} FROM devices WHERE status = ? \
                 ORDER BY created_at ASC, device_id ASC"
            );
            sqlx::query_as::<_, Device>(&sql)
                .bind(status)
                .fetch_all(pool)
                .await
        }
        None => {
            let sql = format!(
                "SELECT {DEVICE_COLUMNS} FROM devices ORDER BY created_at ASC, device_id ASC"
            );
            sqlx::query_as::<_, Device>(&sql).fetch_all(pool).await
        }
    }
}

pub async fn insert(
    pool: &SqlitePool,
    device: &Device,
    credential_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO devices \
         (device_id, name, device_type, platform, firmware_version, created_at, last_seen, status, credential_hash) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&device.device_id)
    .bind(&device.name)
    .bind(&device.device_type)
    .bind(&device.platform)
    .bind(&device.firmware_version)
    .bind(&device.created_at)
    .bind(&device.last_seen)
    .bind(&device.status)
    .bind(credential_hash)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete(pool: &SqlitePool, device_id: &str) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM devices WHERE device_id = ?")
        .bind(device_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}
