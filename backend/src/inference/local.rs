use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use super::provider::{
    normalize_result, InferenceLocation, InferenceProvider, InferenceRequest, InferenceResult,
    ProviderConfig, ProviderError,
};
use super::zscore::DetectorState;

#[derive(Clone)]
pub struct LocalProvider {
    detector: Arc<Mutex<DetectorState>>,
}

impl LocalProvider {
    pub fn new(detector: Arc<Mutex<DetectorState>>) -> Self {
        Self { detector }
    }

    pub fn evaluate_and_record(
        &self,
        request: &InferenceRequest,
    ) -> Result<InferenceResult, ProviderError> {
        let mut detector = self
            .detector
            .lock()
            .map_err(|_| ProviderError::Local("detector lock poisoned".to_string()))?;
        let (score, is_anomaly) = detector.evaluate_and_record(
            &request.device_id,
            &request.measurement_name,
            request.value,
        );
        Ok(normalize_result(
            request,
            InferenceLocation::Local,
            score,
            is_anomaly,
        ))
    }

    /// Manual inference evaluates against the current window without appending.
    pub fn evaluate_only(
        &self,
        request: &InferenceRequest,
    ) -> Result<InferenceResult, ProviderError> {
        let detector = self
            .detector
            .lock()
            .map_err(|_| ProviderError::Local("detector lock poisoned".to_string()))?;
        let (score, is_anomaly) = detector.evaluate_only(
            &request.device_id,
            &request.measurement_name,
            request.value,
        );
        Ok(normalize_result(
            request,
            InferenceLocation::Local,
            score,
            is_anomaly,
        ))
    }
}

#[async_trait]
impl InferenceProvider for LocalProvider {
    fn location(&self) -> InferenceLocation {
        InferenceLocation::Local
    }

    async fn initialize(&self, config: &ProviderConfig) -> Result<(), ProviderError> {
        if config.name != "local" {
            return Err(ProviderError::NotConfigured(
                "unexpected configuration for local provider".to_string(),
            ));
        }
        let detector = self
            .detector
            .lock()
            .map_err(|_| ProviderError::Local("detector lock poisoned".to_string()))?;
        if detector.window_size < detector.warmup_samples {
            return Err(ProviderError::NotConfigured(
                "window_size must be >= warmup_samples".to_string(),
            ));
        }
        Ok(())
    }

    async fn load_model(&self) -> Result<(), ProviderError> {
        Ok(())
    }

    async fn infer(&self, request: InferenceRequest) -> Result<InferenceResult, ProviderError> {
        self.evaluate_and_record(&request)
    }
}
