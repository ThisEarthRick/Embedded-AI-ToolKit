use std::env;
use std::net::SocketAddr;
use std::str::FromStr;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind_addr: SocketAddr,
    pub database_url: String,
    pub mqtt_host: String,
    pub mqtt_port: u16,
    pub mqtt_username: String,
    pub mqtt_password: String,
    /// Local troubleshooting only: skip dynamic-security provisioning and
    /// connect to an anonymous broker. Never used in Docker Compose.
    pub mqtt_dev_mode: bool,
    pub frontend_dir: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let bind_raw = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
        let bind_addr = SocketAddr::from_str(&bind_raw)
            .map_err(|e| format!("invalid BIND_ADDR '{bind_raw}': {e}"))?;

        let database_url =
            env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/eai.db".to_string());

        let mqtt_host = env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let mqtt_port = match env::var("MQTT_PORT") {
            Ok(raw) => raw
                .parse::<u16>()
                .map_err(|_| format!("invalid MQTT_PORT '{raw}'"))?,
            Err(_) => 1883,
        };
        let mqtt_username =
            env::var("MQTT_BACKEND_USERNAME").unwrap_or_else(|_| "eai-backend".to_string());
        let mqtt_password = env::var("MQTT_BACKEND_PASSWORD").unwrap_or_default();
        let mqtt_dev_mode = matches!(
            env::var("MQTT_DEV_MODE")
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "1" | "true" | "yes"
        );
        let frontend_dir = env::var("FRONTEND_DIR")
            .ok()
            .filter(|value| !value.is_empty());

        Ok(Self {
            bind_addr,
            database_url,
            mqtt_host,
            mqtt_port,
            mqtt_username,
            mqtt_password,
            mqtt_dev_mode,
            frontend_dir,
        })
    }
}
