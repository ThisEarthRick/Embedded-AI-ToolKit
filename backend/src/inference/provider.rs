use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::error::AppError;

use super::local::LocalProvider;
use super::remote::RemoteProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InferenceLocation {
    Edge,
    Local,
    Remote,
}

impl InferenceLocation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Edge => "edge",
            Self::Local => "local",
            Self::Remote => "remote",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "edge" => Some(Self::Edge),
            "local" => Some(Self::Local),
            "remote" => Some(Self::Remote),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InferenceRequest {
    pub device_id: String,
    pub measurement_name: String,
    pub value: f64,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct InferenceResult {
    pub device_id: String,
    pub measurement_name: String,
    pub input_value: f64,
    pub score: f64,
    pub is_anomaly: bool,
    pub inference_location: InferenceLocation,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub name: String,
    pub enabled: bool,
    pub endpoint_url: Option<String>,
    pub api_key_env: Option<String>,
    pub timeout_ms: Option<i64>,
}

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("provider is disabled")]
    Disabled,
    #[error("provider is not configured: {0}")]
    NotConfigured(String),
    #[error("missing API key environment variable: {0}")]
    MissingApiKey(String),
    #[error("inference request timed out")]
    Timeout,
    #[error("remote endpoint returned an error: {0}")]
    Upstream(String),
    #[error("remote endpoint is unreachable: {0}")]
    Unreachable(String),
    #[error("invalid provider response: {0}")]
    InvalidResponse(String),
    #[error("local provider error: {0}")]
    Local(String),
}

impl From<ProviderError> for AppError {
    fn from(err: ProviderError) -> Self {
        match err {
            ProviderError::Disabled => {
                AppError::provider_unavailable("Inference provider is disabled")
            }
            ProviderError::NotConfigured(message) => {
                AppError::provider_unavailable(format!("Inference provider is not configured: {message}"))
            }
            ProviderError::MissingApiKey(name) => AppError::provider_unavailable(format!(
                "API key environment variable '{name}' is not set"
            )),
            ProviderError::Timeout => {
                AppError::provider_timeout("Remote inference request timed out")
            }
            ProviderError::Upstream(message) => {
                AppError::provider_upstream(format!("Remote inference failed: {message}"))
            }
            ProviderError::Unreachable(message) => AppError::provider_upstream(format!(
                "Remote inference endpoint is unreachable: {message}"
            )),
            ProviderError::InvalidResponse(message) => AppError::provider_upstream(format!(
                "Invalid remote inference response: {message}"
            )),
            ProviderError::Local(message) => {
                AppError::internal(format!("local inference failed: {message}"))
            }
        }
    }
}

#[async_trait]
pub trait InferenceProvider: Send + Sync {
    #[allow(dead_code)]
    fn location(&self) -> InferenceLocation;
    /// Validate configuration and prepare state.
    async fn initialize(&self, config: &ProviderConfig) -> Result<(), ProviderError>;
    /// Load or prepare the model/statistics needed for inference.
    async fn load_model(&self) -> Result<(), ProviderError>;
    /// Run inference and return a normalized result.
    async fn infer(&self, request: InferenceRequest) -> Result<InferenceResult, ProviderError>;
}

/// The backend owns identity and timing fields so a provider cannot change them.
pub fn normalize_result(
    request: &InferenceRequest,
    location: InferenceLocation,
    score: f64,
    is_anomaly: bool,
) -> InferenceResult {
    InferenceResult {
        device_id: request.device_id.clone(),
        measurement_name: request.measurement_name.clone(),
        input_value: request.value,
        score,
        is_anomaly,
        inference_location: location,
        timestamp: request.timestamp,
    }
}

/// Server-side provider registry. Edge inference runs on the device and is not
/// a server provider.
#[allow(dead_code)]
pub enum ServerProvider {
    Local(LocalProvider),
    Remote(RemoteProvider),
}

#[async_trait]
impl InferenceProvider for ServerProvider {
    fn location(&self) -> InferenceLocation {
        match self {
            ServerProvider::Local(provider) => provider.location(),
            ServerProvider::Remote(provider) => provider.location(),
        }
    }

    async fn initialize(&self, config: &ProviderConfig) -> Result<(), ProviderError> {
        match self {
            ServerProvider::Local(provider) => provider.initialize(config).await,
            ServerProvider::Remote(provider) => provider.initialize(config).await,
        }
    }

    async fn load_model(&self) -> Result<(), ProviderError> {
        match self {
            ServerProvider::Local(provider) => provider.load_model().await,
            ServerProvider::Remote(provider) => provider.load_model().await,
        }
    }

    async fn infer(&self, request: InferenceRequest) -> Result<InferenceResult, ProviderError> {
        match self {
            ServerProvider::Local(provider) => provider.infer(request).await,
            ServerProvider::Remote(provider) => provider.infer(request).await,
        }
    }
}
