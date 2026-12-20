-- Initial schema for the Embedded AI Toolkit MVP.

CREATE TABLE devices (
  device_id        TEXT PRIMARY KEY,
  name             TEXT NOT NULL,
  device_type      TEXT NOT NULL CHECK (device_type IN ('microcontroller','linux','simulator')),
  platform         TEXT NOT NULL,
  firmware_version TEXT,
  created_at       TEXT NOT NULL,
  last_seen        TEXT,
  status           TEXT NOT NULL DEFAULT 'offline' CHECK (status IN ('online','offline')),
  credential_hash  TEXT NOT NULL
);
CREATE INDEX idx_devices_status ON devices(status);

CREATE TABLE telemetry (
  telemetry_id     INTEGER PRIMARY KEY AUTOINCREMENT,
  device_id        TEXT NOT NULL REFERENCES devices(device_id) ON DELETE CASCADE,
  measurement_name TEXT NOT NULL,
  value            REAL NOT NULL,
  timestamp        TEXT NOT NULL,
  received_at      TEXT NOT NULL
);
CREATE INDEX idx_telemetry_device_measurement_time
  ON telemetry(device_id, measurement_name, timestamp);
CREATE INDEX idx_telemetry_device_time ON telemetry(device_id, timestamp);

CREATE TABLE anomalies (
  anomaly_id           INTEGER PRIMARY KEY AUTOINCREMENT,
  device_id            TEXT NOT NULL REFERENCES devices(device_id) ON DELETE CASCADE,
  measurement_name     TEXT NOT NULL,
  input_value          REAL NOT NULL,
  score                REAL NOT NULL,
  is_anomaly           INTEGER NOT NULL CHECK (is_anomaly IN (0, 1)),
  inference_location   TEXT NOT NULL CHECK (inference_location IN ('edge','local','remote')),
  timestamp            TEXT NOT NULL
);
CREATE INDEX idx_anomalies_device_time ON anomalies(device_id, timestamp);
CREATE INDEX idx_anomalies_flag_time ON anomalies(is_anomaly, timestamp);
CREATE INDEX idx_anomalies_location ON anomalies(inference_location);

CREATE TABLE inference_providers (
  name         TEXT PRIMARY KEY,
  kind         TEXT NOT NULL CHECK (kind IN ('local','remote')),
  enabled      INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
  endpoint_url TEXT,
  api_key_env  TEXT,
  timeout_ms   INTEGER,
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
);

CREATE TABLE settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
