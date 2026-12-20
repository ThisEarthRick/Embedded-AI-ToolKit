use std::sync::Arc;

use tokio::sync::{mpsc, Mutex};

use crate::error::AppError;
use crate::providers;
use crate::state::AppState;

use super::provider::InferenceRequest;
use super::remote::RemoteJob;
use super::service::{provider_config_from_row, run_remote_provider, store_result};

pub fn spawn_workers(state: AppState, rx: mpsc::Receiver<RemoteJob>, count: usize) {
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..count {
        let rx = rx.clone();
        let state = state.clone();
        tokio::spawn(async move {
            loop {
                let job = {
                    let mut guard = rx.lock().await;
                    guard.recv().await
                };
                let Some(job) = job else {
                    break;
                };
                if let Err(err) = process_job(&state, job).await {
                    tracing::warn!(error = %err, "remote inference failed; result dropped");
                }
            }
        });
    }
}

async fn process_job(state: &AppState, job: RemoteJob) -> Result<(), AppError> {
    let Some(row) = providers::repo::find(&state.db, "remote").await? else {
        return Ok(());
    };
    let config = provider_config_from_row(&row);
    if !config.enabled || config.endpoint_url.is_none() {
        return Ok(());
    }
    let request = InferenceRequest {
        device_id: job.device_id,
        measurement_name: job.measurement_name,
        value: job.value,
        timestamp: job.timestamp,
    };
    let result = run_remote_provider(&config, request).await?;
    store_result(state, &result).await?;
    Ok(())
}
