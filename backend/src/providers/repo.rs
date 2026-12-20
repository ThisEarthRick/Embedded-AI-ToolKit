use sqlx::SqlitePool;

use crate::util;

use super::model::ProviderRow;

const PROVIDER_COLUMNS: &str = "name, kind, enabled, endpoint_url, api_key_env, timeout_ms";

pub async fn list(pool: &SqlitePool) -> Result<Vec<ProviderRow>, sqlx::Error> {
    let sql = format!(
        "SELECT {PROVIDER_COLUMNS} FROM inference_providers \
         ORDER BY CASE name WHEN 'local' THEN 0 WHEN 'remote' THEN 1 ELSE 2 END, name"
    );
    sqlx::query_as::<_, ProviderRow>(&sql).fetch_all(pool).await
}

pub async fn find(pool: &SqlitePool, name: &str) -> Result<Option<ProviderRow>, sqlx::Error> {
    let sql = format!("SELECT {PROVIDER_COLUMNS} FROM inference_providers WHERE name = ?");
    sqlx::query_as::<_, ProviderRow>(&sql)
        .bind(name)
        .fetch_optional(pool)
        .await
}

pub async fn update_remote(
    pool: &SqlitePool,
    enabled: bool,
    endpoint_url: Option<&str>,
    api_key_env: Option<&str>,
    timeout_ms: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE inference_providers \
         SET enabled = ?, endpoint_url = ?, api_key_env = ?, timeout_ms = ?, updated_at = ? \
         WHERE name = 'remote'",
    )
    .bind(enabled)
    .bind(endpoint_url)
    .bind(api_key_env)
    .bind(timeout_ms)
    .bind(util::now_rfc3339())
    .execute(pool)
    .await?;
    Ok(())
}
