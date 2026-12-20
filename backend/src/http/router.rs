use axum::extract::DefaultBodyLimit;
use axum::routing::{get, patch, post};
use axum::Router;
use tower_http::trace::TraceLayer;

use crate::state::AppState;
use crate::{anomalies, devices, http, inference, overview, providers, realtime, settings, telemetry};

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/health", get(http::health::health))
        .route(
            "/api/v1/devices",
            get(devices::routes::list).post(devices::routes::register),
        )
        .route(
            "/api/v1/devices/{device_id}",
            get(devices::routes::get_one).delete(devices::routes::delete_device),
        )
        .route(
            "/api/v1/devices/{device_id}/commands",
            post(devices::routes::send_command),
        )
        .route("/api/v1/telemetry", get(telemetry::routes::list))
        .route("/api/v1/anomalies", get(anomalies::routes::list))
        .route("/api/v1/inference", post(inference::routes::run))
        .route("/api/v1/overview", get(overview::routes::overview))
        .route(
            "/api/v1/settings",
            get(settings::routes::get_settings).put(settings::routes::put_settings),
        )
        .route("/api/v1/providers", get(providers::routes::list))
        .route(
            "/api/v1/providers/{name}",
            patch(providers::routes::patch_provider),
        )
        .route("/api/v1/ws", get(realtime::ws::ws_handler))
        .fallback(http::static_files::fallback)
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
