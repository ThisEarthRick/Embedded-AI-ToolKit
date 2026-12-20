mod anomalies;
mod config;
mod db;
mod devices;
mod error;
mod http;
mod inference;
mod mqtt;
mod overview;
mod providers;
mod realtime;
mod settings;
mod state;
mod telemetry;
mod util;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{broadcast, mpsc, oneshot, Mutex as AsyncMutex};
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::inference::worker;
use crate::inference::zscore::DetectorState;
use crate::realtime::events::ServerEvent;
use crate::state::AppState;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    if let Err(err) = run().await {
        tracing::error!(error = %err, "fatal startup error");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env()?;
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    db::seed(&pool).await?;

    let settings = settings::repo::load(&pool)
        .await
        .map_err(|err| format!("failed to load settings: {err}"))?;
    let detector = Arc::new(Mutex::new(DetectorState::new(
        settings.anomaly_threshold,
        settings.anomaly_warmup_samples as usize,
        settings.anomaly_window_size as usize,
    )));

    let (events, _) = broadcast::channel::<ServerEvent>(1024);
    let (remote_tx, remote_rx) = mpsc::channel(1024);

    let (mqtt_client, eventloop) = mqtt::build_client(&config);
    let mqtt_connected = Arc::new(AtomicBool::new(false));
    let control_waiter = Arc::new(AsyncMutex::new(None::<oneshot::Sender<serde_json::Value>>));
    let provision_lock = Arc::new(AsyncMutex::new(()));

    let frontend = config.frontend_dir.as_ref().map(|dir| {
        let index = std::path::Path::new(dir).join("index.html");
        Arc::new(ServeDir::new(dir).fallback(ServeFile::new(index)))
    });

    let state = AppState {
        db: pool.clone(),
        config: Arc::new(config.clone()),
        events,
        detector,
        remote_tx,
        mqtt: mqtt_client,
        mqtt_connected,
        control_waiter,
        provision_lock,
        frontend,
    };

    mqtt::spawn_eventloop(eventloop, state.clone());
    worker::spawn_workers(state.clone(), remote_rx, 4);
    spawn_offline_sweeper(state.clone());

    let app = http::router::build_router(state.clone());
    let listener = tokio::net::TcpListener::bind(config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "EAI Toolkit backend listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

fn spawn_offline_sweeper(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(10));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            if let Err(err) = sweep_offline(&state).await {
                tracing::warn!(error = %err, "offline sweeper failed");
            }
        }
    });
}

async fn sweep_offline(state: &AppState) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let settings = settings::repo::load(&state.db)
        .await
        .map_err(|err| err.to_string())?;
    let cutoff = util::format_ts(
        chrono::Utc::now() - chrono::Duration::seconds(settings.device_offline_timeout_seconds),
    );

    let stale: Vec<devices::model::Device> = sqlx::query_as(
        "SELECT device_id, name, device_type, platform, firmware_version, created_at, last_seen, status \
         FROM devices WHERE status = 'online' AND (last_seen IS NULL OR last_seen < ?)",
    )
    .bind(&cutoff)
    .fetch_all(&state.db)
    .await?;
    if stale.is_empty() {
        return Ok(());
    }

    let mut tx = state.db.begin().await?;
    for device in &stale {
        sqlx::query("UPDATE devices SET status = 'offline' WHERE device_id = ? AND status = 'online'")
            .bind(&device.device_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    for mut device in stale {
        device.status = "offline".to_string();
        let _ = state.events.send(ServerEvent::DeviceStatus(device));
    }
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
