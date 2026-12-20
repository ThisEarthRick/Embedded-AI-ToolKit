# Embedded AI Toolkit — Architecture (MVP)

**Status:** Draft for approval
**Scope:** MVP v1.0 (see `SPECIFICATION.md`)
**License:** Apache 2.0

This document covers the MVP architecture. It contains:

1. Specification analysis (gaps, inconsistencies, architectural problems).
2. Backend architecture (Rust, Axum, Tokio, SQLx).
3. AI provider abstraction.
4. Database schema.
5. Frontend architecture (HTML, CSS, TypeScript, no framework).
6. Deployment model.
7. Simulator and SDK boundaries.
8. Monorepo structure.
9. Technical risks and mitigations.

Wire contracts are in `docs/API.md` and `docs/MQTT_PROTOCOL.md`.

---

## 1. Design goals and constraints

- The backend is written in Rust and stays in Rust (Axum + Tokio + SQLx + SQLite).
- The frontend uses plain HTML, CSS and TypeScript. Vite is only a dev server and build tool.
- The platform runs fully offline after installation. No paid service is required.
- The simulator must prove every hardware-dependent flow. No physical device is required.
- Add no abstraction or dependency that the MVP does not need.
- Respect the non-goals in `SPECIFICATION.md` §8.

The MVP makes one explicit assumption: **the platform is deployed as a single backend
instance on a trusted local network**. There is no user login and no horizontal scaling.
Both points are out of scope for the MVP (see §2).

---

## 2. Specification analysis

### 2.1 Gaps and inconsistencies

| # | Finding | Resolution in this design |
|---|---------|---------------------------|
| 1 | The spec requires MQTT authentication and rejected messages (NFR, FR-02), but it does not define how device credentials reach the broker. | The broker uses Mosquitto's dynamic security plugin. Device registration issues a random token once, stores only its SHA-256 hash in `devices.credential_hash`, and provisions a per-device MQTT client and topic ACL through the broker control API. Device username = `device_id`, password = token, client ID = `device_id`. |
| 2 | The spec gives no payload schema for `status`, `commands`, or `inference`. | All four topics have explicit JSON schemas in `docs/MQTT_PROTOCOL.md`. |
| 3 | It is unclear which direction the `inference` topic flows, and where edge results go. | `inference` is device → backend: the device publishes local edge results. Backend-side execution (local or remote) is triggered by telemetry ingestion or `POST /api/v1/inference`. |
| 4 | Connection state is undefined: no heartbeat, no offline rule, no status values. `devices.status` and "last seen" overlap. | Only two states exist: `online` and `offline`. Devices publish retained status and set a retained LWT to `offline`. The backend also runs an offline sweeper based on `last_seen` (default timeout 60 s). `last_seen` is always updated from backend receipt time. |
| 5 | Z-score requirements lack detail: window size, state scope, update order, warm-up default, zero-variance result, restart behavior. | The detector keeps a per `(device_id, measurement_name)` rolling window (default 100 samples, warm-up 20). It scores a sample against previous samples only, then inserts it. `stddev == 0` or fewer than `warm-up` samples gives `score = 0.0`, `is_anomaly = false`. State is in memory and resets on restart (safe: warm-up restarts too). |
| 6 | Device time and server time are both implied. Clocks on embedded devices drift or are unset. | Telemetry and inference timestamps are required RFC 3339 values and must not be more than 5 minutes in the future. The backend stores device time as `timestamp` and its own time as `received_at` (telemetry) or uses receipt time for `last_seen`. Charts use device time. |
| 7 | The remote provider has no HTTP request/response contract, and no free remote endpoint exists for acceptance testing. | The contract is generic: `POST <endpoint_url>` with a small JSON body. An optional, local Python mock server is included in the repo (Docker Compose profile `demo`) so criterion 10 can be tested offline. |
| 8 | "Provider configuration is managed separately" and "no external API secrets in plaintext" are stated, but no storage model is given. | The `inference_providers` table stores only non-secret fields plus the **name** of an environment variable (`api_key_env`). The backend reads the value from the environment at call time. No secret is stored in SQLite. |
| 9 | FR-07 asks for inference requests but gives no shape. Manual inference semantics are ambiguous (does it change detector state?). | `POST /api/v1/inference` evaluates one value with the local or remote provider, stores the result, and does not change live detector history. `edge` is rejected by the API because only a device can run edge inference. |
| 10 | Device deletion with credentials and dependent rows is not described. | `DELETE` removes the device, cascades telemetry and anomaly rows (foreign keys enabled), and deletes the broker client and role. If broker revocation fails, the API returns 503 and the DB change is not made. |
| 11 | No pagination or size limits exist. Telemetry is unbounded. | List endpoints have `limit`/`offset` with hard caps (`telemetry` max 5000, `anomalies` max 1000). MQTT messages are capped at 16 KiB and 32 measurements. No retention policy in the MVP; this is a documented risk. |
| 12 | No REST or WebSocket authentication is in scope (§8 excludes user and role systems). | The backend binds to `127.0.0.1` by default. Docker Compose exposes port 8080. The design assumes a trusted local network and documents a reverse proxy as the future boundary. |
| 13 | "Frontend serving" is listed for Docker Compose, but there is no statement whether the frontend is a separate server. | The Rust backend serves the built `frontend/dist` as static files. One origin, no CORS, one fewer container. Vite dev server proxies `/api` and `/ws` during development. |
| 14 | The ESP32 example must be "compilable" without hardware, but no toolchain is guaranteed. | The example is a small ESP-IDF project with a documented build command. CI compilation is optional and does not gate MVP acceptance. Runtime behavior is covered by the simulator using the same JSON contract. |
| 15 | Devices could publish a payload `device_id` that differs from the topic, or publish to another device's topic. | Broker ACLs restrict every device to its own four topics. The backend also rejects any message where payload `device_id` differs from the topic segment or is not registered in `devices`. |
| 16 | Newly registered devices have no defined initial status. | Registration inserts `status = 'offline'`, `last_seen = null`. Status becomes `online` on the first `online` message or telemetry/inference message. |

### 2.2 Architectural problems found

1. **Remote inference can block MQTT ingestion.** A slow HTTP endpoint must never stop
   telemetry storage. Mitigation: local detection is synchronous and cheap; remote
   detection runs in a bounded background queue after the telemetry commit. Failures are
   logged, not retried in the MVP.
2. **Two writers to shared detector state.** Parallel per-message tasks could reorder
   samples for the same measurement. Mitigation: local detection runs inline in the
   single MQTT ingestion task, in arrival order. Remote workers do not touch detector
   state.
3. **SQLite single-writer limits.** Mitigation: WAL mode, `busy_timeout = 5s`, short
   transactions, and modest simulator rates. One backend instance only.
4. **Static secrets in Compose.** The broker admin password is required from the
   environment (`.env`, not committed). Registration tokens are random and stored hashed.
5. **Edge results are self-reported.** The backend trusts `is_anomaly` and `score` from
   edge devices (documented MVP choice). It validates types and the `edge` location only.

---

## 3. Backend architecture

### 3.1 Process and runtime model

One Rust binary (`backend`) owns all server work: REST API, WebSocket, MQTT ingestion,
inference, SQLite access, and static frontend files. Tokio runs the async work.

```
                 ┌──────────────────────────── backend (single process) ───────────────────────────┐
                 │                                                                                │
  Browser ──HTTP─┼─► Axum REST (/api/v1/*) ──► feature services ──► SQLx pool ──► SQLite (WAL)    │
          ◄─WS───┼─◄ Axum WebSocket (/api/v1/ws) ◄── broadcast::Sender<ServerEvent>               │
                 │                     ▲                       ▲                                  │
                 │                     │                       │                                  │
                 │   local inference (inline)        remote worker queue (bounded)              │
                 │                     ▲                       │                                  │
                 │        MQTT ingest task (rumqttc)           ▼ reqwest (5s timeout)             │
                 │             ▲                     external HTTP inference endpoint             │
                 └─────────────┼──────────────────────────────────────────────────────────────────┘
                               │ MQTT (QoS 1)
                        Mosquitto broker (dynamic security)
                               ▲
                 Simulator / ESP32 / Linux SDK devices
```

Background tasks started in `main.rs`:

| Task | Purpose |
|------|---------|
| MQTT eventloop | Connect/reconnect, subscribe, receive messages, publish commands, send provisioning control messages. |
| MQTT ingestion | Validate each incoming message, write telemetry/status/inference, run local inference inline, send events. |
| Remote inference worker(s) | Bounded queue (capacity 1024), 4 workers, per-call timeout from provider config. |
| Offline sweeper | Every 10 s, mark `online` devices with `last_seen` older than the timeout as `offline` and broadcast the change. |

### 3.2 Module layout (Rust)

The exact structure can evolve, but responsibilities stay separated:

```
backend/src/
  main.rs          bootstrap: config, tracing, DB pool, migrations, seed, tasks, router
  config.rs        environment configuration
  error.rs         AppError + IntoResponse (JSON error envelope)
  state.rs         AppState { db, config, events, detector, remote_tx, mqtt_client }
  db.rs            pool options, migrations, OpenAPI-free helpers
  devices/         model.rs, repo.rs, routes.rs, credentials.rs
  telemetry/       model.rs, repo.rs, routes.rs
  anomalies/       model.rs, repo.rs, routes.rs   (table `anomalies` stores all results)
  inference/       provider.rs (trait + normalized types), local.rs, remote.rs,
                   zscore.rs, service.rs, worker.rs, routes.rs
  providers/       model.rs, repo.rs, routes.rs   (inference_providers config)
  settings/        model.rs, repo.rs, routes.rs
  overview/        routes.rs, repo.rs             (dashboard aggregate query)
  mqtt/            mod.rs, inbox.rs (validation + dispatch), publisher.rs, provisioning.rs
  realtime/        events.rs (ServerEvent), ws.rs
  http/            router.rs, static_files.rs, health.rs
```

Feature folders hold route handlers, SQL, and types together. This keeps a change local
and avoids a layer-based layout with many tiny files.

### 3.3 Dependencies (minimal set)

| Crate | Use |
|-------|-----|
| `axum` (`ws`) | HTTP + WebSocket server |
| `tokio` | async runtime, sync primitives, signals, time |
| `tower-http` (`fs`, `trace`) | static files, request tracing |
| `sqlx` (`runtime-tokio`, `sqlite`, `chrono`, `migrate`) | async SQLite access and migrations |
| `serde`, `serde_json` | JSON |
| `rumqttc` | MQTT client |
| `reqwest` (`json`, `rustls-tls`, no defaults) | remote inference HTTP client |
| `chrono` (`serde`) | RFC 3339 timestamps |
| `tracing`, `tracing-subscriber` (`env-filter`) | structured logs |
| `thiserror` | typed errors |
| `sha2`, `hex`, `rand` | token generation and hashing |
| `async-trait` | object-safe async provider trait |
| `uuid` (`v4`) | command IDs |

No ORM, no migration CLI at runtime (migrations are embedded), no CORS crate (same
origin in production, Vite proxy in development), no OpenSSL (rustls).

### 3.4 State shared by handlers

`AppState` is cloned as an `Arc`:

- `db: SqlitePool` — max 5 connections, WAL, `foreign_keys = ON`, `busy_timeout = 5s`.
- `config: Config` — bind address, MQTT settings, frontend directory.
- `events: broadcast::Sender<ServerEvent>` — capacity 1024, fan-out to WebSocket clients.
- `detector: Arc<Mutex<DetectorState>>` — z-score windows, settings values.
- `remote_tx: mpsc::Sender<RemoteJob>` — bounded remote inference queue.
- `mqtt: rumqttc::AsyncClient` — command publishing and broker provisioning.
- `mqtt_connected: Arc<AtomicBool>` — lets command API return 503 when disconnected.

SQLite settings are read on each settings change and at startup. Provider config is
queried when needed. No cache invalidation complexity is added.

### 3.5 Error handling

All handlers return `Result<Json<T>, AppError>`. `AppError` maps to:

```json
{ "error": { "code": "validation_error", "message": "human readable text", "details": [] } }
```

Typed variants: `Validation`, `NotFound`, `Conflict`, `Unprocessable`, `BrokerUnavailable`,
`ProviderUnavailable`, `ProviderTimeout`, `ProviderUpstream`, `Internal`. Internal errors
are logged with context and returned without secrets. Incoming MQTT data is never trusted:
every payload is parsed into typed structs and checked before any database write.

Logs never include device tokens, broker passwords, or API keys. Device logs use
`device_id` only. Received MQTT messages with invalid JSON, unknown device, wrong
`device_id`, or out-of-range timestamps are dropped with a rate-limited warning.

### 3.6 Telemetry ingestion pipeline

MQTT ingest task receives `eai/devices/{device_id}/telemetry`:

1. Validate payload (size already bounded by MQTT client; JSON schema; topic/payload
   `device_id` equality; measurement name and finite numeric values; timestamp rules).
2. Load/confirm the device exists (cached? no — one indexed `SELECT`).
3. Start a short transaction:
   - insert one `telemetry` row per measurement,
   - update `devices.last_seen`, set `status = 'online'` (if it changed),
   - if the active server provider is `local`, evaluate each measurement with the
     in-memory detector and insert `anomalies` rows.
4. Commit, then broadcast events (`telemetry` per row, `device_status` if changed,
   `anomaly` per result).
5. If the active server provider is `remote`, push one job per measurement to the
   remote queue (after commit). If the queue is full, log a warning and skip inference;
   telemetry is already safe.

Status messages: update `status`, `last_seen`, optional `firmware_version`, broadcast
`device_status` when changed. Inference messages: insert into `anomalies` with location
`edge`, broadcast `anomaly`. No re-evaluation.

### 3.7 MQTT client behavior

- Client ID `eai-backend`, clean session false, QoS 1 subscriptions to
  `eai/devices/+/telemetry`, `eai/devices/+/status`, `eai/devices/+/inference`.
- Reconnect loop with exponential backoff (1 s → 30 s). Subscriptions are re-sent after
  each connect (idempotent).
- Publishing commands uses QoS 1, not retained. If the publish channel fails or the
  connection flag is false, `POST .../commands` returns 503.
- Device provisioning uses the same client: publish JSON commands to
  `$CONTROL/dynamic-security/v1`, wait for the correlated response on the response topic.
  The backend verifies the response before reporting registration/deletion success.

### 3.8 API layer

REST routes live under `/api/v1` (contracts in `docs/API.md`). Shared validation helpers:
device ID pattern, measurement name pattern, RFC 3339 range parsing, pagination bounds,
finite numbers. WebSocket endpoint `/api/v1/ws` upgrades, registers a broadcast receiver,
sends a `hello` frame, forwards `ServerEvent`s as text JSON, and handles lagged receivers
by sending a `resync` event instead of closing. No subscriptions: all events go to all
clients, and pages filter by `device_id`. This is sufficient for one dashboard and one
backend instance.

Static frontend: `tower_http::services::ServeDir` with `index.html` fallback and cache
headers disabled for `index.html`. `/api/*` is routed before static files.

---

## 4. AI provider abstraction

### 4.1 Common interface

```rust
pub enum InferenceLocation { Edge, Local, Remote }

pub struct InferenceRequest {
    pub device_id: String,
    pub measurement_name: String,
    pub value: f64,
    pub timestamp: DateTime<Utc>,
}

pub struct InferenceResult {
    pub device_id: String,
    pub measurement_name: String,
    pub input_value: f64,
    pub score: f64,
    pub is_anomaly: bool,
    pub inference_location: InferenceLocation,
    pub timestamp: DateTime<Utc>,
}

#[async_trait]
pub trait InferenceProvider: Send + Sync {
    fn location(&self) -> InferenceLocation;
    /// Validate configuration and prepare state. Called at startup and after config change.
    async fn initialize(&self, config: &ProviderConfig) -> Result<(), ProviderError>;
    /// Load or prepare the model/statistics needed for inference.
    async fn load_model(&self) -> Result<(), ProviderError>;
    /// Run inference and return a normalized result (location is set by the backend).
    async fn infer(&self, request: InferenceRequest) -> Result<InferenceResult, ProviderError>;
}
```

Errors are reported through the `Result` type with typed `ProviderError` values.
To avoid empty ceremony, `initialize` and `load_model` are real for local (load settings
and reset/trim windows) and no-ops with config validation for remote. The backend always
fixes `device_id`, `measurement_name`, `input_value`, `timestamp`, and
`inference_location` on the result from the request, so a provider cannot change them.

The registry is a small enum behind the trait:

```rust
pub enum ServerProvider { Local(LocalProvider), Remote(RemoteProvider) }
```

`ServerProvider` implements `InferenceProvider` by delegation. Edge is **not** a server
provider: edge inference runs on the device and reports through MQTT.

### 4.2 Local provider — Z-score detector

Algorithm (exact semantics; mirrored in the simulator and ESP32 example):

- Key: `(device_id, measurement_name)`.
- State: ordered window of up to `window_size` previous values (default 100), plus
  sample count for diagnostics.
- Settings (persisted in `settings`, editable via API):
  - `anomaly_threshold` (default `3.0`),
  - `anomaly_warmup_samples` (default `20`),
  - `anomaly_window_size` (default `100`, must be ≥ warm-up).
- On a sample `x`:
  1. If `window.len() < warm_up`: `score = 0.0`, `is_anomaly = false` (warming up).
  2. Else compute `mean` and population standard deviation `std` over the window
     (divide by `n`).
  3. If `std <= 1e-12`: `score = 0.0`, `is_anomaly = false` (zero variance is handled
     conservatively, never `NaN`/`Infinity`).
  4. Else `score = (x - mean) / std` (signed z-score) and
     `is_anomaly = score.abs() > threshold`.
  5. Append `x` to the window and trim to `window_size`.
- Chained values that are exactly equal to the mean produce score 0.
- `window` holds raw `f64` values only. Values must be finite (checked at the edge).
- On restart, all windows are empty → the detector warms up again. This avoids false
  anomalies from stale state and needs no schema.

The local provider is called inline by ingestion (order preserved) and by
`POST /api/v1/inference`. The manual endpoint evaluates against the current window
**without** appending the value.

### 4.3 Remote provider — HTTP contract

Configured in `inference_providers` row `name = 'remote'`:

- `endpoint_url` (http/https),
- `api_key_env` (name of an environment variable, may be null),
- `timeout_ms` (default 5000, range 100..30000),
- `enabled` (must be true to be selected as active provider).

Request sent by the backend:

```http
POST {endpoint_url}
Content-Type: application/json
Authorization: Bearer <value of env var>   (only when api_key_env is set)

{
  "device_id": "sim-001",
  "measurement_name": "temperature",
  "value": 50.0,
  "timestamp": "2026-12-15T10:00:00.000Z"
}
```

Response expected (2xx):

```json
{ "score": 4.21, "is_anomaly": true }
```

Validation of the response: JSON object, `score` finite number, `is_anomaly` boolean;
extra fields ignored. Non-2xx → `ProviderUpstream`; timeout/network error →
`ProviderTimeout`/`ProviderUnavailable`; missing referenced env var →
`ProviderUnavailable` (configuration error). For automatic ingestion inference, errors
are logged and the result is dropped (no retry). For `POST /api/v1/inference`, errors map
to HTTP 502/503/504.

For offline acceptance testing, `examples/temperature-anomaly/mock-remote-inference/`
contains a small Python standard-library HTTP server that implements this contract with
the same Z-score logic. It is an optional Compose service under profile `demo`.

### 4.4 Edge provider contract (device side)

The device runs the same Z-score algorithm and publishes to
`eai/devices/{device_id}/inference` with `inference_location: "edge"`. The simulator
implements this in Python using the Python SDK. The ESP32 example implements the same
JSON contract in C++. The backend stores accepted edge results in `anomalies` and
broadcasts them. The backend does not re-run detection on edge results.

### 4.5 Routing policy

- Backend side (`active_provider` setting): `local` (default) or `remote`. Applied to all
  incoming telemetry measurements automatically.
- Edge results always accepted from MQTT, whatever `active_provider` is.
- Manual REST inference may request `local` or `remote`; omitting `location` uses
  `active_provider`; `edge` is rejected with 422.
- The provider is never selected by the device for backend calls.

---

## 5. Database schema (SQLite)

Migrations are embedded in the binary (`sqlx::migrate!`) and run at startup. Connections
enable `PRAGMA foreign_keys = ON`, WAL journal mode, and `busy_timeout = 5000`. Timestamps
are stored as UTC RFC 3339 text (`YYYY-MM-DDTHH:MM:SS.sssZ`).

```sql
CREATE TABLE devices (
  device_id        TEXT PRIMARY KEY,            -- ^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$, not "eai-backend"
  name             TEXT NOT NULL,
  device_type      TEXT NOT NULL CHECK (device_type IN ('microcontroller','linux','simulator')),
  platform         TEXT NOT NULL,
  firmware_version TEXT,
  created_at       TEXT NOT NULL,
  last_seen        TEXT,
  status           TEXT NOT NULL DEFAULT 'offline' CHECK (status IN ('online','offline')),
  credential_hash  TEXT NOT NULL                -- hex SHA-256 of issued token
);
CREATE INDEX idx_devices_status ON devices(status);

CREATE TABLE telemetry (
  telemetry_id     INTEGER PRIMARY KEY AUTOINCREMENT,
  device_id        TEXT NOT NULL REFERENCES devices(device_id) ON DELETE CASCADE,
  measurement_name TEXT NOT NULL,
  value            REAL NOT NULL,
  timestamp        TEXT NOT NULL,               -- device time
  received_at      TEXT NOT NULL                -- backend time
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
  name         TEXT PRIMARY KEY,                -- 'local' (built-in), 'remote'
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
  value      TEXT NOT NULL,                     -- JSON scalar
  updated_at TEXT NOT NULL
);
```

Seed data at startup (idempotent): settings defaults and provider rows:

- settings: `anomaly_threshold=3.0`, `anomaly_warmup_samples=20`,
  `anomaly_window_size=100`, `active_provider="local"`,
  `device_offline_timeout_seconds=60`.
- providers: `local` (kind `local`, enabled, no endpoint) and `remote`
  (kind `remote`, disabled, `endpoint_url = null`, `timeout_ms = 5000`).

Notes:

- `anomalies` stores **all** inference results (normal and anomalous), not only flagged
  ones. The column `is_anomaly` and API filters separate them. The spec table name
  `Anomaly` is kept.
- The spec field `device_fk` is represented by `device_id` referencing
  `devices(device_id)`.
- Token generation: 32 random bytes, encoded as `eai_` + 43 base64url characters. Only
  SHA-256 hex is stored. SHA-256 is sufficient because the token has 256 bits of entropy
  and is never user-chosen; this avoids a password-hashing dependency and slow verification.
- No retention or aggregation tables in the MVP. Data grows with device traffic; see risks.

---

## 6. Frontend architecture

### 6.1 Principles

- Plain HTML, CSS, TypeScript. No runtime UI library, no CSS framework, no chart library.
- Dev dependencies only: `vite`, `typescript`.
- One HTML shell. Pages are TypeScript modules that mount into a container and return an
  explicit `unmount()` for cleanup (abort in-flight fetches, remove listeners).
- All network access goes through typed modules that mirror `docs/API.md`. The contract
  is the only source of API shapes.
- All rendering uses DOM creation (`createElement`, `textContent`). Never inject API data
  with `innerHTML`.
- All text is HTML-escaped by construction. No inline scripts, no CDN assets, system
  fonts only (works offline).

### 6.2 Structure

```
frontend/
  index.html
  package.json          scripts: dev, build, preview, typecheck
  tsconfig.json         strict mode
  vite.config.ts        dev proxy /api -> http://127.0.0.1:8080 (ws: true); outDir dist
  src/
    main.ts             app shell, router start, WebSocket start
    router.ts           hash router (#/..., #/devices/:id), cleanup on navigate
    types.ts            Device, Telemetry, Anomaly, Settings, Provider, WsEvent, ...
    api/
      http.ts           fetch wrapper, error envelope parsing, query builder, timeout
      devices.ts telemetry.ts anomalies.ts inference.ts providers.ts settings.ts overview.ts
    realtime/
      events.ts         typed event bus (addEventListener/removeEventListener)
      ws.ts             WebSocket client with reconnect/backoff and resync handling
    state/
      devices.ts        small shared snapshot for nav/selectors (subscribe/notify)
    charts/
      line-chart.ts     Canvas 2D time-series chart: axes, labels, grid, hover tooltip, resize
    components/
      nav.ts            responsive sidebar/header
      status-badge.ts, table.ts, time-range.ts, notice.ts, confirm.ts, form-field.ts
    pages/
      overview.ts devices.ts device-details.ts telemetry.ts anomalies.ts settings.ts
    styles/
      tokens.css layout.css components.css pages.css
```

### 6.3 Routing

Hash routes: `#/`, `#/devices`, `#/devices/{device_id}`, `#/telemetry`, `#/ai`,
`#/settings`. Hash routing avoids server rewrites and works with any static file server.
The router matches a path pattern, calls `unmount()` on the previous page, then
`mount(container, params)`. Unknown routes render a simple not-found view.

### 6.4 Pages and data sources

| Page | Route | Content | Endpoints |
|------|-------|---------|-----------|
| Overview | `#/` | Stat cards (devices, online, offline, measurements), recent anomalies table | `GET /overview`, `GET /anomalies?is_anomaly=true&limit=10`; live events |
| Devices | `#/devices` | Device list, status, last seen; register form; delete; open details | `POST /devices`, `GET /devices`, `DELETE /devices/{id}` |
| Device Details | `#/devices/{id}` | Info, live connection state, latest telemetry, per-measurement historical charts, anomaly history | `GET /devices/{id}`, `GET /telemetry?device_id=...`, `GET /anomalies?device_id=...`; live events |
| Telemetry | `#/telemetry` | Device and measurement selectors, range filter, table with timestamps and values, chart | `GET /devices`, `GET /telemetry` |
| AI / Anomaly Detection | `#/ai` | Anomaly result table with filters (device, location, anomalies only), manual inference test form | `GET /anomalies`, `POST /inference`, `GET /devices`; live anomaly events |
| Settings | `#/settings` | Z-score settings, offline timeout, active provider, remote provider form (URL, timeout, env var name, enabled), key-presence indicator | `GET/PUT /settings`, `GET /providers`, `PATCH /providers/remote` |

Registration response shows the device credential once in a notice with a copy button
and a warning that it cannot be retrieved again. Navigation does not clear it until the
user dismisses it.

### 6.5 Realtime updates

- `ws.ts` connects to `ws(s)://<same-origin>/api/v1/ws`. On connect it receives `hello`.
- On close/error it reconnects with exponential backoff (1 s → 30 s) and on reopening
  triggers a `resync` callback so visible pages refetch REST data.
- Incoming events are typed (`telemetry`, `device_status`, `anomaly`, `resync`). Pages
  subscribe only to events they need and filter by device ID where relevant.
- Events update UI incrementally: status badges, stat counters, anomaly tables, chart
  append. If data is incomplete (e.g., after `resync`), the page refetches.
- WebSocket is optional for correctness: every page works with REST alone; WebSocket
  only makes it live.

### 6.6 Charts (no chart library)

`line-chart.ts` renders with Canvas 2D:

- One chart per `(device, measurement)` on Device Details; one chart on Telemetry.
- Input: array of `{timestamp, value}`, already filtered to a range.
- Responsive resize via `ResizeObserver`; device pixel ratio aware.
- Downsample on the client with a stride when a series has more than ~2000 points for
  rendering speed; keep raw values for the tooltip.
- Simple hover tooltip shows timestamp and value. No zooming, no pan/brush in the MVP.
- Time range presets (15 min, 1 h, 6 h, 24 h) plus custom from/to on Telemetry.

### 6.7 Styles and responsiveness

- CSS custom properties for color, spacing, radius, typography.
- Layout: sidebar on wide screens (≥ 900 px), top bar with wrapping nav on narrow screens.
- Tables scroll horizontally within a bounded container. Forms use labeled native
  controls. Focus styles are visible. No external fonts or icons; use text/SVG symbols.
- One light theme in the MVP to keep scope tight.

### 6.8 Validation and error UX

- `http.ts` parses error envelopes into typed `ApiError` and surfaces readable messages.
- Forms validate client-side for bounds (threshold > 0, warm-up ≤ window, URL scheme) and
  show server-side field errors from `details`.
- Network failures show a dismissible notice; pages keep the last loaded data.
- Loading, empty, and error states exist for every async section.

---

## 7. Deployment model (Docker Compose)

`infrastructure/docker-compose.yml` runs:

| Service | Image/build | Purpose | Volumes |
|---------|-------------|---------|---------|
| `mosquitto` | `eclipse-mosquitto:2.0.18` (pinned) | MQTT broker, dynamic security plugin, persistence | `mosquitto-data:/mosquitto/data`, config mount |
| `backend` | multi-stage build: Node builds frontend, Rust builds backend, slim runtime | REST + WS + MQTT ingestion + static frontend | `eai-data:/data` (SQLite) |
| `mock-inference` (profile `demo`) | `python:3.12-slim`, stdlib script | local stand-in for an external HTTP inference endpoint | none |

- Ports: `1883` (MQTT) and `8080` (HTTP/WS/UI). Backend listens on `0.0.0.0:8080` in
  Compose; default in code is `127.0.0.1:8080`.
- Mosquitto config: `listener 1883`, `allow_anonymous false`, dynamic security plugin
  `/usr/lib/mosquitto_dynamic_security.so` (path confirmed for the official image),
  `plugin_opt_config_file /mosquitto/data/dynamic-security.json`, `persistence true`.
- First start: a small entrypoint script creates `dynamic-security.json` with
  `mosquitto_ctrl dynsec init` using the backend admin username/password from the
  environment, then starts the broker. The backend connects with those credentials.
- Environment: `.env` copied from `.env.example` (not committed). Required:
  `MQTT_BACKEND_PASSWORD`. Optional: `REMOTE_INFERENCE_API_KEY` (passed through for the
  remote provider). Backend config: `DATABASE_URL=sqlite:///data/eai.db`,
  `MQTT_HOST=mosquitto`, `MQTT_PORT=1883`, `MQTT_BACKEND_USERNAME=eai-backend`,
  `FRONTEND_DIR=/app/frontend/dist`, `BIND_ADDR=0.0.0.0:8080`, `RUST_LOG=info`.
- Healthchecks: Mosquitto (TCP/auth check), backend `GET /api/v1/health`.
- No external service is contacted at runtime unless the user configures a remote
  provider URL. The frontend loads no CDN resources.

Local development without Docker for the backend/frontend: run Mosquitto in Compose,
`cargo run` in `backend/`, and `npm run dev` in `frontend/` (Vite proxies `/api`).
The production image is the only place where the frontend build is embedded.

**Trade-off:** serving the frontend from the Rust binary removes a container and CORS,
but couples frontend deploys to the backend image and adds a Node stage to the image
build. A separate nginx container was rejected as unnecessary for the MVP.

---

## 8. Simulator and SDK boundaries

- **Python SDK (`sdk/python/`)**: package `eai_toolkit` with `MqttDevice` and REST
  registration helper. Uses `paho-mqtt` (only non-stdlib dependency). Implements
  telemetry/status publishing, retained LWT, command subscription, a callback-based
  message loop, and edge Z-score helper matching §4.2 exactly.
- **Simulator (`simulator/`)**: a Python application built on the Python SDK. It
  registers itself via REST if needed (idempotent check), connects with the issued
  token, publishes temperature and humidity, supports abnormal readings on command or
  schedule, simulates disconnect/reconnect (publishes `offline` retained, closes, later
  reconnects and publishes `online`), and runs edge inference publishing to the
  `inference` topic.
- **ESP32 SDK/example (`sdk/esp32/`)**: ESP-IDF C++ project using Wi-Fi, SNTP time
  sync, esp-mqtt with LWT and credentials from config (never committed), cJSON,
  telemetry/status publishing, command handling, and a Z-score example that publishes an
  edge inference result. Build instructions target ESP-IDF; runtime testing requires a
  board and is documented separately.
- **Examples (`examples/temperature-anomaly/`)**: sample payloads, curl walkthrough, and
  the optional mock remote inference server used for acceptance criterion 10.

---

## 9. Monorepo structure

```
embedded-ai-toolkit/
├── backend/
│   ├── Cargo.toml
│   ├── Cargo.lock
│   ├── Dockerfile
│   ├── migrations/
│   │   └── 0001_init.sql
│   └── src/
│       ├── main.rs
│       ├── config.rs
│       ├── error.rs
│       ├── state.rs
│       ├── db.rs
│       ├── devices/
│       ├── telemetry/
│       ├── anomalies/
│       ├── inference/
│       ├── providers/
│       ├── settings/
│       ├── overview/
│       ├── mqtt/
│       ├── realtime/
│       └── http/
├── frontend/
│   ├── index.html
│   ├── package.json
│   ├── package-lock.json
│   ├── tsconfig.json
│   ├── vite.config.ts
│   └── src/
│       ├── main.ts
│       ├── router.ts
│       ├── types.ts
│       ├── api/
│       ├── realtime/
│       ├── state/
│       ├── charts/
│       ├── components/
│       ├── pages/
│       └── styles/
├── sdk/
│   ├── python/
│   │   ├── pyproject.toml
│   │   └── eai_toolkit/
│   └── esp32/
│       ├── CMakeLists.txt
│       ├── sdkconfig.defaults
│       ├── main/
│       └── README.md
├── simulator/
│   ├── pyproject.toml
│   ├── simulator/
│   │   └── __main__.py
│   └── README.md
├── infrastructure/
│   ├── docker-compose.yml
│   ├── Dockerfile (multi-stage backend + frontend)
│   ├── mosquitto/
│   │   ├── mosquitto.conf
│   │   └── entrypoint.sh
│   └── .env.example
├── examples/
│   └── temperature-anomaly/
│       ├── README.md
│       └── mock-remote-inference/
│           └── server.py
├── docs/
│   ├── ARCHITECTURE.md
│   ├── API.md
│   ├── MQTT_PROTOCOL.md
│   └── ... (build/run docs added during implementation)
├── scripts/
│   └── smoke-test.sh (optional acceptance smoke check)
├── SPECIFICATION.md
├── CONTRIBUTING.md
├── AGENTS.md
├── LICENSE (Apache-2.0)
└── README.md
```

---

## 10. Technical risks and mitigations

| Risk | Impact | Mitigation |
|------|--------|------------|
| 14-day scope is wide (backend, dashboard, simulator, 2 SDKs, Docker, docs). | Unfinished acceptance criteria. | Build one vertical slice first (register → MQTT telemetry → DB → REST → dashboard → local anomaly), then remote, edge simulator, ESP32 example, docs. Keep UI features to the listed six pages. |
| Mosquitto dynamic security setup is the most complex infrastructure step. | Device registration or auth fails in Compose. | Pin broker image 2.0.18; bootstrap script tested in the smoke check; backend provisioning has typed errors and returns 503; document a clearly labeled local-dev fallback (`allow_anonymous true`) for troubleshooting only. |
| Broker credentials and API secrets leak into logs or git. | Security requirement violation. | `.env*` in `.gitignore`; `.env.example` only; no secret logging; tokens stored hashed; secrets referenced by env variable name only. |
| SQLite write contention under fast telemetry. | Slow API/ingest, busy errors. | WAL, `busy_timeout`, short transactions, indexed queries, pagination caps; simulator default rate modest (~1–2 s). Single writer assumed. |
| Database grows without bound (no retention in scope). | Disk fill over long runs. | Documented limitation; caps on queries; can be added post-MVP. |
| Remote provider is slow or down. | Dashboard stalls or telemetry is lost. | Telemetry commits first; remote work is off the ingest path in a bounded queue with timeout; failures logged; manual calls return explicit 502/503/504; mock provider proves the contract offline. |
| Detector state is lost on restart. | Warm-up repeats; an anomaly right after restart may be missed. | Documented; warm-up restarts to prevent false positives. Single instance means no cross-instance inconsistency. |
| Device clocks are wrong. | Charts show wrong times; timestamp validation rejects traffic. | Require RFC 3339 timestamps; reject >5 min in the future; store `received_at`; ESP32 example uses SNTP; simulator uses UTC clock. Document clock sync. |
| QoS 1 duplicates. | Duplicate telemetry/anomaly rows. | Accepted for MVP; documented. No dedupe index because devices may legitimately publish multiple samples with identical values. |
| No REST/WS authentication. | Anyone on the network can view or register devices. | Local trusted deployment assumption; backend binds `127.0.0.1` by default; Compose exposes only 8080; reverse proxy/auth is a documented future boundary. |
| XSS in dashboard from device names/measurements. | Browser compromise. | All rendering via DOM APIs and `textContent`; no `innerHTML` with API data; measurement keys validated. |
| ESP32 toolchain not available in CI/evaluation environment. | Criterion 12 hard to prove. | Minimal ESP-IDF project with documented build steps; contract covered by simulator; CI compile is best effort. |
| Chart performance with large ranges. | Slow page, dropped frames. | Query caps (5000 rows), client-side stride downsampling, Canvas 2D, one chart per measurement. |
| WebSocket broadcast lag under burst. | Missed live updates. | Capacity 1024; lagged receiver gets `resync` and pages refetch REST data. |

---

## 11. Implementation order (after approval)

1. **Foundation:** repo scaffold, Compose + Mosquitto auth, migrations, config, health.
2. **Device + MQTT core:** registration/credentials/broker provisioning, devices API,
   ingest telemetry/status, offline sweeper.
3. **Inference:** Z-score local provider, settings, anomalies storage, manual inference,
   remote provider + mock server.
4. **Frontend:** shell/router/styles, API client, WS, Overview, Devices, Details,
   Telemetry, AI, Settings pages, line chart.
5. **Simulator + Python SDK:** normal/abnormal telemetry, disconnect/reconnect, edge
   inference, command handling.
6. **ESP32 SDK/example** and example docs, README, smoke test.
