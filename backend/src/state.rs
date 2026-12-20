use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use rumqttc::AsyncClient;
use sqlx::SqlitePool;
use tokio::sync::{broadcast, mpsc, oneshot, Mutex as AsyncMutex};
use tower_http::services::{ServeDir, ServeFile};

use crate::config::Config;
use crate::inference::remote::RemoteJob;
use crate::inference::zscore::DetectorState;
use crate::realtime::events::ServerEvent;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: Arc<Config>,
    pub events: broadcast::Sender<ServerEvent>,
    pub detector: Arc<Mutex<DetectorState>>,
    pub remote_tx: mpsc::Sender<RemoteJob>,
    pub mqtt: AsyncClient,
    pub mqtt_connected: Arc<AtomicBool>,
    pub control_waiter: Arc<AsyncMutex<Option<oneshot::Sender<serde_json::Value>>>>,
    pub provision_lock: Arc<AsyncMutex<()>>,
    pub frontend: Option<Arc<ServeDir<ServeFile>>>,
}
