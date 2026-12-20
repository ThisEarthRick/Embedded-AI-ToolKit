use axum::extract::State;
use axum::Json;

use crate::error::{AppError, FieldError};
use crate::http::extract::ApiJson;
use crate::providers;
use crate::settings::model::Settings;
use crate::settings::repo;
use crate::state::AppState;

pub async fn get_settings(State(state): State<AppState>) -> Result<Json<Settings>, AppError> {
    Ok(Json(repo::load(&state.db).await?))
}

pub async fn put_settings(
    State(state): State<AppState>,
    ApiJson(settings): ApiJson<Settings>,
) -> Result<Json<Settings>, AppError> {
    let mut details = Vec::new();

    if !settings.anomaly_threshold.is_finite()
        || settings.anomaly_threshold <= 0.0
        || settings.anomaly_threshold > 1000.0
    {
        details.push(FieldError::new(
            "anomaly_threshold",
            "must be a finite number greater than 0 and at most 1000",
        ));
    }
    if !(1..=1000).contains(&settings.anomaly_warmup_samples) {
        details.push(FieldError::new(
            "anomaly_warmup_samples",
            "must be an integer between 1 and 1000",
        ));
    }
    if !(1..=10000).contains(&settings.anomaly_window_size) {
        details.push(FieldError::new(
            "anomaly_window_size",
            "must be an integer between 1 and 10000",
        ));
    } else if settings.anomaly_window_size < settings.anomaly_warmup_samples {
        details.push(FieldError::new(
            "anomaly_window_size",
            "must be greater than or equal to anomaly_warmup_samples",
        ));
    }
    if !matches!(settings.active_provider.as_str(), "local" | "remote") {
        details.push(FieldError::new(
            "active_provider",
            "must be 'local' or 'remote'",
        ));
    }
    if !(5..=3600).contains(&settings.device_offline_timeout_seconds) {
        details.push(FieldError::new(
            "device_offline_timeout_seconds",
            "must be an integer between 5 and 3600",
        ));
    }

    if !details.is_empty() {
        return Err(AppError::validation_details(
            "Request validation failed",
            details,
        ));
    }

    if settings.active_provider == "remote" {
        let remote = providers::repo::find(&state.db, "remote")
            .await?
            .ok_or_else(|| AppError::internal("remote provider row missing"))?;
        if !remote.enabled || remote.endpoint_url.is_none() {
            return Err(AppError::unprocessable(
                "Remote provider is disabled or has no endpoint_url",
            ));
        }
    }

    repo::save(&state.db, &settings).await?;

    {
        let mut detector = state
            .detector
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        detector.update_settings(
            settings.anomaly_threshold,
            settings.anomaly_warmup_samples as usize,
            settings.anomaly_window_size as usize,
        );
    }

    Ok(Json(settings))
}
