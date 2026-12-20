use serde::Serialize;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ProviderRow {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub endpoint_url: Option<String>,
    pub api_key_env: Option<String>,
    pub timeout_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderView {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub endpoint_url: Option<String>,
    pub api_key_env: Option<String>,
    pub timeout_ms: Option<i64>,
    pub api_key_configured: bool,
}

impl ProviderRow {
    pub fn to_view(&self) -> ProviderView {
        let api_key_configured = self
            .api_key_env
            .as_ref()
            .map(|env_name| {
                std::env::var(env_name)
                    .map(|value| !value.is_empty())
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        ProviderView {
            name: self.name.clone(),
            kind: self.kind.clone(),
            enabled: self.enabled,
            endpoint_url: self.endpoint_url.clone(),
            api_key_env: self.api_key_env.clone(),
            timeout_ms: self.timeout_ms,
            api_key_configured,
        }
    }
}
