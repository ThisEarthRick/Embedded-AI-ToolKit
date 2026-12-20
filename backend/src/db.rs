use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;

use crate::util::now_rfc3339;

pub async fn connect(database_url: &str) -> Result<SqlitePool, sqlx::Error> {
    // SQLite does not create missing parent directories itself.
    if let Some(path) = database_url.strip_prefix("sqlite://") {
        let path = path.split('?').next().unwrap_or(path);
        if !path.is_empty() && path != ":memory:" {
            if let Some(parent) = std::path::Path::new(path).parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
        }
    }

    let options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));

    SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
}

pub async fn migrate(pool: &SqlitePool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}

pub async fn seed(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let now = now_rfc3339();
    let mut tx = pool.begin().await?;

    let settings_defaults = [
        ("anomaly_threshold", "3.0"),
        ("anomaly_warmup_samples", "20"),
        ("anomaly_window_size", "100"),
        ("active_provider", "\"local\""),
        ("device_offline_timeout_seconds", "60"),
    ];
    for (key, value) in settings_defaults {
        sqlx::query(
            "INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES (?, ?, ?)",
        )
        .bind(key)
        .bind(value)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "INSERT OR IGNORE INTO inference_providers \
         (name, kind, enabled, endpoint_url, api_key_env, timeout_ms, created_at, updated_at) \
         VALUES ('local', 'local', 1, NULL, NULL, NULL, ?, ?), \
                ('remote', 'remote', 0, NULL, NULL, 5000, ?, ?)",
    )
    .bind(&now)
    .bind(&now)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}
