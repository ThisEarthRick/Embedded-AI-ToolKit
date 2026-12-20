use chrono::Utc;

use crate::anomalies::model::AnomalyItem;
use crate::anomalies::repo as anomalies_repo;
use crate::error::AppError;
use crate::providers;
use crate::realtime::events::ServerEvent;
use crate::settings::repo as settings_repo;
use crate::state::AppState;
use crate::util;

use super::local::LocalProvider;
use super::provider::{
    InferenceLocation, InferenceProvider, InferenceRequest, InferenceResult, ProviderConfig,
    ServerProvider,
};
use super::remote::RemoteProvider;

pub fn provider_config_from_row(row: &providers::model::ProviderRow) -> ProviderConfig {
    ProviderConfig {
        name: row.name.clone(),
        enabled: row.enabled,
        endpoint_url: row.endpoint_url.clone(),
        api_key_env: row.api_key_env.clone(),
        timeout_ms: row.timeout_ms,
    }
}

/// Runs the full provider lifecycle (initialize, load_model, infer) for the
/// remote provider.
pub async fn run_remote_provider(
    config: &ProviderConfig,
    request: InferenceRequest,
) -> Result<InferenceResult, AppError> {
    let provider = ServerProvider::Remote(RemoteProvider::new());
    provider.initialize(config).await.map_err(AppError::from)?;
    provider.load_model().await.map_err(AppError::from)?;
    provider.infer(request).await.map_err(AppError::from)
}

pub async fn store_result(
    state: &AppState,
    result: &InferenceResult,
) -> Result<AnomalyItem, AppError> {
    let timestamp = util::format_ts(result.timestamp);
    let mut conn = state.db.acquire().await?;
    let anomaly_id = anomalies_repo::insert(
        &mut conn,
        &result.device_id,
        &result.measurement_name,
        result.input_value,
        result.score,
        result.is_anomaly,
        result.inference_location.as_str(),
        &timestamp,
    )
    .await?;
    drop(conn);

    let item = AnomalyItem {
        anomaly_id,
        device_id: result.device_id.clone(),
        measurement_name: result.measurement_name.clone(),
        input_value: result.input_value,
        score: result.score,
        is_anomaly: result.is_anomaly,
        inference_location: result.inference_location.as_str().to_string(),
        timestamp,
    };
    let _ = state.events.send(ServerEvent::Anomaly(item.clone()));
    Ok(item)
}

pub async fn run_manual_inference(
    state: &AppState,
    device_id: String,
    measurement_name: String,
    value: f64,
    location: Option<InferenceLocation>,
) -> Result<AnomalyItem, AppError> {
    let chosen = match location {
        Some(InferenceLocation::Edge) => {
            return Err(AppError::unprocessable(
                "Edge inference runs only on a device; use 'local' or 'remote'",
            ))
        }
        Some(location) => location,
        None => {
            let settings = settings_repo::load(&state.db).await?;
            InferenceLocation::parse(&settings.active_provider)
                .ok_or_else(|| AppError::internal("invalid active_provider setting"))?
        }
    };

    let request = InferenceRequest {
        device_id,
        measurement_name,
        value,
        timestamp: Utc::now(),
    };

    let result = match chosen {
        InferenceLocation::Local => LocalProvider::new(state.detector.clone())
            .evaluate_only(&request)
            .map_err(AppError::from)?,
        InferenceLocation::Remote => {
            let row = providers::repo::find(&state.db, "remote")
                .await?
                .ok_or_else(|| AppError::provider_unavailable("Remote provider is not configured"))?;
            let config = provider_config_from_row(&row);
            run_remote_provider(&config, request).await?
        }
        InferenceLocation::Edge => unreachable!("edge is rejected above"),
    };

    store_result(state, &result).await
}
