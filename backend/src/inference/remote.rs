use std::sync::RwLock;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use super::provider::{
    normalize_result, InferenceLocation, InferenceProvider, InferenceRequest, InferenceResult,
    ProviderConfig, ProviderError,
};

#[derive(Debug, Clone)]
pub struct RemoteJob {
    pub device_id: String,
    pub measurement_name: String,
    pub value: f64,
    pub timestamp: DateTime<Utc>,
}

pub struct RemoteProvider {
    config: RwLock<Option<ProviderConfig>>,
}

impl Default for RemoteProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteProvider {
    pub fn new() -> Self {
        Self {
            config: RwLock::new(None),
        }
    }

    fn set_config(&self, config: ProviderConfig) {
        let mut guard = self
            .config
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(config);
    }

    async fn infer_with_config(
        &self,
        config: &ProviderConfig,
        request: InferenceRequest,
    ) -> Result<InferenceResult, ProviderError> {
        if !config.enabled {
            return Err(ProviderError::Disabled);
        }
        let endpoint = config
            .endpoint_url
            .as_deref()
            .filter(|url| !url.is_empty())
            .ok_or_else(|| ProviderError::NotConfigured("endpoint_url is not set".to_string()))?;

        // The key is read from the environment at call time and never stored.
        let api_key = match &config.api_key_env {
            Some(env_name) => {
                let value = std::env::var(env_name)
                    .ok()
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| ProviderError::MissingApiKey(env_name.clone()))?;
                Some(value)
            }
            None => None,
        };

        let timeout_ms = config.timeout_ms.unwrap_or(5000).clamp(100, 30000) as u64;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(timeout_ms))
            .build()
            .map_err(|err| ProviderError::Unreachable(err.to_string()))?;

        let body = serde_json::json!({
            "device_id": &request.device_id,
            "measurement_name": &request.measurement_name,
            "value": request.value,
            "timestamp": crate::util::format_ts(request.timestamp),
        });

        let mut builder = client.post(endpoint).json(&body);
        if let Some(key) = api_key {
            builder = builder.bearer_auth(key);
        }

        let response = builder.send().await.map_err(|err| {
            if err.is_timeout() {
                ProviderError::Timeout
            } else {
                ProviderError::Unreachable(sanitize_request_error(&err))
            }
        })?;

        let status = response.status();
        if !status.is_success() {
            return Err(ProviderError::Upstream(format!(
                "HTTP {}",
                status.as_u16()
            )));
        }

        let raw: serde_json::Value = response
            .json()
            .await
            .map_err(|_| ProviderError::InvalidResponse("body is not valid JSON".to_string()))?;
        let object = raw.as_object().ok_or_else(|| {
            ProviderError::InvalidResponse("body must be a JSON object".to_string())
        })?;
        let score = object
            .get("score")
            .and_then(serde_json::Value::as_f64)
            .filter(|value| value.is_finite())
            .ok_or_else(|| {
                ProviderError::InvalidResponse("'score' must be a finite number".to_string())
            })?;
        let is_anomaly = object
            .get("is_anomaly")
            .and_then(serde_json::Value::as_bool)
            .ok_or_else(|| {
                ProviderError::InvalidResponse("'is_anomaly' must be a boolean".to_string())
            })?;

        Ok(normalize_result(
            &request,
            InferenceLocation::Remote,
            score,
            is_anomaly,
        ))
    }
}

fn sanitize_request_error(err: &reqwest::Error) -> String {
    if err.is_connect() {
        "connection failed".to_string()
    } else if err.is_request() {
        "request failed".to_string()
    } else {
        "network error".to_string()
    }
}

#[async_trait]
impl InferenceProvider for RemoteProvider {
    fn location(&self) -> InferenceLocation {
        InferenceLocation::Remote
    }

    async fn initialize(&self, config: &ProviderConfig) -> Result<(), ProviderError> {
        if !config.enabled {
            return Err(ProviderError::Disabled);
        }
        if config
            .endpoint_url
            .as_deref()
            .map(|url| url.is_empty())
            .unwrap_or(true)
        {
            return Err(ProviderError::NotConfigured(
                "endpoint_url is not set".to_string(),
            ));
        }
        if let Some(env_name) = &config.api_key_env {
            let present = std::env::var(env_name)
                .map(|value| !value.is_empty())
                .unwrap_or(false);
            if !present {
                return Err(ProviderError::MissingApiKey(env_name.clone()));
            }
        }
        self.set_config(config.clone());
        Ok(())
    }

    async fn load_model(&self) -> Result<(), ProviderError> {
        let initialized = self
            .config
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some();
        if !initialized {
            return Err(ProviderError::NotConfigured(
                "provider is not initialized".to_string(),
            ));
        }
        Ok(())
    }

    async fn infer(&self, request: InferenceRequest) -> Result<InferenceResult, ProviderError> {
        let config = self
            .config
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .ok_or_else(|| {
                ProviderError::NotConfigured("provider is not initialized".to_string())
            })?;
        self.infer_with_config(&config, request).await
    }
}
