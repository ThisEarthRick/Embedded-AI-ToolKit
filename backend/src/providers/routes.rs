use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Deserializer};

use crate::error::{AppError, FieldError};
use crate::http::extract::ApiJson;
use crate::providers::model::ProviderView;
use crate::providers::repo;
use crate::settings;
use crate::state::AppState;
use crate::util;

pub async fn list(
    State(state): State<AppState>,
) -> Result<Json<util::Items<ProviderView>>, AppError> {
    let rows = repo::list(&state.db).await?;
    let items = rows.iter().map(|row| row.to_view()).collect();
    Ok(Json(util::Items { items }))
}

/// Distinguishes an omitted field (`None`) from an explicit `null` (`Some(None)`).
fn double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchRemote {
    #[serde(default, deserialize_with = "double_option")]
    endpoint_url: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    api_key_env: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    timeout_ms: Option<Option<i64>>,
    #[serde(default, deserialize_with = "double_option")]
    enabled: Option<Option<bool>>,
}

pub async fn patch_provider(
    State(state): State<AppState>,
    Path(name): Path<String>,
    ApiJson(patch): ApiJson<PatchRemote>,
) -> Result<Json<ProviderView>, AppError> {
    if name == "local" {
        return Err(AppError::unprocessable(
            "The local provider is built-in and cannot be modified",
        ));
    }
    if name != "remote" {
        return Err(AppError::not_found(format!(
            "Unknown provider '{name}'"
        )));
    }

    let row = repo::find(&state.db, "remote")
        .await?
        .ok_or_else(|| AppError::internal("remote provider row missing"))?;

    let mut details = Vec::new();

    let endpoint_update = match patch.endpoint_url {
        None => None,
        Some(None) => Some(None),
        Some(Some(url)) => {
            if !util::is_valid_http_url(&url) {
                details.push(FieldError::new(
                    "endpoint_url",
                    "must be an http:// or https:// URL of at most 512 characters",
                ));
            }
            Some(Some(url))
        }
    };
    let api_key_update = match patch.api_key_env {
        None => None,
        Some(None) => Some(None),
        Some(Some(env_name)) => {
            if !util::is_valid_env_var_name(&env_name) {
                details.push(FieldError::new(
                    "api_key_env",
                    "must match ^[A-Z][A-Z0-9_]{0,63}$",
                ));
            }
            Some(Some(env_name))
        }
    };
    let timeout_update = match patch.timeout_ms {
        None => None,
        Some(None) => {
            details.push(FieldError::new(
                "timeout_ms",
                "must be an integer between 100 and 30000",
            ));
            None
        }
        Some(Some(ms)) => {
            if !(100..=30000).contains(&ms) {
                details.push(FieldError::new(
                    "timeout_ms",
                    "must be an integer between 100 and 30000",
                ));
            }
            Some(ms)
        }
    };
    let enabled_update = match patch.enabled {
        None => None,
        Some(None) => {
            details.push(FieldError::new("enabled", "must be a boolean"));
            None
        }
        Some(Some(value)) => Some(value),
    };

    if !details.is_empty() {
        return Err(AppError::validation_details(
            "Request validation failed",
            details,
        ));
    }

    let new_endpoint = match endpoint_update {
        Some(value) => value,
        None => row.endpoint_url.clone(),
    };
    let new_api_key_env = match api_key_update {
        Some(value) => value,
        None => row.api_key_env.clone(),
    };
    let new_timeout = timeout_update.or(row.timeout_ms).unwrap_or(5000);
    let new_enabled = enabled_update.unwrap_or(row.enabled);

    if new_enabled && new_endpoint.is_none() {
        return Err(AppError::validation_details(
            "Request validation failed",
            vec![FieldError::new(
                "endpoint_url",
                "required (non-null) when enabling the remote provider",
            )],
        ));
    }

    if !new_enabled {
        let current = settings::repo::load(&state.db).await?;
        if current.active_provider == "remote" {
            return Err(AppError::unprocessable(
                "Cannot disable the remote provider while it is the active provider",
            ));
        }
    }

    repo::update_remote(
        &state.db,
        new_enabled,
        new_endpoint.as_deref(),
        new_api_key_env.as_deref(),
        new_timeout,
    )
    .await?;

    let updated = repo::find(&state.db, "remote")
        .await?
        .ok_or_else(|| AppError::internal("remote provider row missing"))?;
    Ok(Json(updated.to_view()))
}
