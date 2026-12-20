# Embedded AI Toolkit

Open-source developer platform for AI-powered embedded systems (MVP).

The toolkit collects telemetry from microcontrollers and Linux devices over MQTT,
stores it in SQLite, runs Z-score anomaly detection on the edge, in the Rust
backend, or through an external HTTP inference endpoint, and shows live results
in a plain HTML/CSS/TypeScript dashboard.

## Components

| Path | Description |
|------|-------------|
| `backend/` | Rust backend: Axum REST API, WebSocket, MQTT ingestion (rumqttc), SQLx/SQLite, inference providers, static frontend serving |
| `frontend/` | Plain HTML, CSS, TypeScript dashboard built with Vite (no UI framework, no chart library) |
| `sdk/python/` | Python device SDK (`MqttDevice`, REST registration helper, Z-score detector) |
| `simulator/` | Python device simulator (telemetry, edge inference, commands, anomaly injection, reconnect) — see [simulator/README.md](simulator/README.md) |
| `sdk/esp32/` | ESP-IDF C++ example implementing the same MQTT contract — see [sdk/esp32/README.md](sdk/esp32/README.md) |
| `examples/temperature-anomaly/` | Mock remote inference server, sample payloads, and walkthrough — see [examples/temperature-anomaly/README.md](examples/temperature-anomaly/README.md) |
| `infrastructure/` | Docker Compose, multi-stage Dockerfile, Mosquitto dynamic-security setup |
| `scripts/smoke-test.sh` | Optional REST smoke test against a running backend |
| `docs/` | Architecture, API reference, and MQTT protocol contracts |

Contracts:

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — design, Z-score semantics, remote provider contract, schema.
- [docs/API.md](docs/API.md) — REST `/api/v1` and WebSocket contracts.
- [docs/MQTT_PROTOCOL.md](docs/MQTT_PROTOCOL.md) — topics, auth, payload schemas, commands.
- [SPECIFICATION.md](SPECIFICATION.md) — MVP specification.

## Dashboard

The dashboard uses hash routes and updates live through the WebSocket:

| Page | Route | Content |
|------|-------|---------|
| Overview | `#/` | Device counts, measurement count, recent anomalies |
| Devices | `#/devices` | Device list, registration form (credential shown once), delete with confirmation |
| Device details | `#/devices/{id}` | Device info, recent telemetry, historical charts, anomaly history |
| Telemetry | `#/telemetry` | Device and measurement filters, time range, table, chart |
| AI / Anomalies | `#/ai` | Edge, local, and remote results with filters, plus a manual inference test form |
| Settings | `#/settings` | Z-score settings, offline timeout, active provider, remote provider form |

## Quick start (Docker Compose)

Requirements: Docker Engine with Compose v2.

```sh
cd infrastructure
cp .env.example .env
# Edit .env and set MQTT_BACKEND_PASSWORD to a long random value
docker compose up --build -d
```

Open <http://127.0.0.1:8080>. Check the backend:

```sh
curl http://127.0.0.1:8080/api/v1/health
# {"status":"ok","database":"ok"}
```

Start the optional mock remote inference endpoint (Compose profile `demo`):

```sh
docker compose --profile demo up -d mock-inference
```

Stop the stack: `docker compose down` (add `-v` to also delete SQLite and
Mosquitto data volumes).

## Run the simulator

The simulator registers itself through the REST API on first start, stores the
issued credential in `simulator/.state/<device_id>.json` (ignored by git), then
connects to MQTT.

```sh
python3 -m venv .venv
. .venv/bin/activate
pip install -e sdk/python -e simulator

python -m simulator --device-id sim-001 \
  --api-url http://127.0.0.1:8080 \
  --mqtt-host 127.0.0.1 --mqtt-port 1883 \
  --anomaly-every 30 --reconnect-every 120
```

The package also installs an `eai-simulator` command. To use an existing
credential, pass `--token`, set `EAI_DEVICE_TOKEN`, or keep the state file.
Delete and re-register the device to get a new credential.

Useful options:

| Option | Default | Description |
|--------|---------|-------------|
| `--interval` | `2000` | Telemetry interval in ms |
| `--edge-inference` / `--no-edge-inference` | enabled | Publish edge Z-score results |
| `--threshold` / `--warmup` / `--window` | `3.0` / `20` / `100` | Edge detector settings |
| `--anomaly-every` | `0` | Inject an abnormal temperature every N seconds |
| `--reconnect-every` | `0` | Simulate disconnect/reconnect every N seconds |

Default behavior:

- publishes `temperature` and `humidity` every 2 seconds;
- publishes edge Z-score results for every measurement (disable with
  `--no-edge-inference` or the `set_edge_inference` command);
- handles `set_interval`, `set_edge_inference`, and `inject_anomaly` commands;
- with `--anomaly-every N`, injects an abnormal temperature every N seconds;
- with `--reconnect-every N`, publishes retained `offline`, disconnects for
  3 seconds, reconnects, and publishes retained `online`.

See [simulator/README.md](simulator/README.md) for all options and
[examples/temperature-anomaly/README.md](examples/temperature-anomaly/README.md)
for command examples and the remote provider walkthrough.

## Remote inference provider

The backend ships two providers: `local` (built-in Z-score detector, default)
and `remote` (HTTP endpoint). Configure the remote provider in **Settings** or
through the API:

```sh
# Enable the mock endpoint started with the "demo" Compose profile
curl -s -X PATCH http://127.0.0.1:8080/api/v1/providers/remote \
  -H 'Content-Type: application/json' \
  -d '{"endpoint_url":"http://mock-inference:8090/infer","timeout_ms":5000,"enabled":true}'

# Switch automatic telemetry inference to the remote provider
curl -s -X PUT http://127.0.0.1:8080/api/v1/settings \
  -H 'Content-Type: application/json' \
  -d '{"anomaly_threshold":3.0,"anomaly_warmup_samples":20,"anomaly_window_size":100,"active_provider":"remote","device_offline_timeout_seconds":60}'
```

The remote endpoint must accept `POST` with a JSON body and return
`{"score": <number>, "is_anomaly": <boolean>}`. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) §4.3 for the full contract.

For a local run without Docker, start the mock server directly:

```sh
python3 examples/temperature-anomaly/mock-remote-inference/server.py --port 8090
```

Then set `endpoint_url` to `http://127.0.0.1:8090/infer`. To require an API
key, set `MOCK_API_KEY` for the mock server and pass the same value to the
backend as `REMOTE_INFERENCE_API_KEY`, then set `api_key_env` to
`REMOTE_INFERENCE_API_KEY` on the provider. The key never enters SQLite.

## Local development without Docker

Requirements: Rust (stable), Node.js 20.19+ or 22.12+ (Vite 7), Python 3.10+,
and an MQTT broker for device registration and telemetry (Eclipse Mosquitto
2.0.x).

1. Start an MQTT broker. For local troubleshooting only, an anonymous broker
   works when the backend runs with `MQTT_DEV_MODE=true` (device broker
   provisioning is skipped and devices connect without broker accounts). Never
   use `MQTT_DEV_MODE` in Compose or on an untrusted network.

2. Start the backend:

   ```sh
   cd backend
   cargo run
   # Defaults: 127.0.0.1:8080, sqlite://data/eai.db, MQTT 127.0.0.1:1883
   ```

3. Start the frontend dev server (Vite proxies `/api` and WebSocket to port 8080):

   ```sh
   cd frontend
   npm install
   npm run dev
   # http://127.0.0.1:5173
   ```

4. Optional mock remote inference server:

   ```sh
   python3 examples/temperature-anomaly/mock-remote-inference/server.py --port 8090
   ```

## Backend configuration

| Variable | Default | Purpose |
|----------|---------|---------|
| `BIND_ADDR` | `127.0.0.1:8080` | HTTP/WebSocket listen address (`0.0.0.0:8080` in Compose) |
| `DATABASE_URL` | `sqlite://data/eai.db` | SQLite location |
| `MQTT_HOST` | `127.0.0.1` | MQTT broker host |
| `MQTT_PORT` | `1883` | MQTT broker port |
| `MQTT_BACKEND_USERNAME` | `eai-backend` | Broker admin username |
| `MQTT_BACKEND_PASSWORD` | empty | Broker admin password (required with dynamic security) |
| `MQTT_DEV_MODE` | `false` | Local troubleshooting only: anonymous broker, skip dynamic-security provisioning |
| `FRONTEND_DIR` | unset | Directory with built frontend (`index.html` + assets) |
| `RUST_LOG` | `info` | Log filter (`tracing-subscriber`) |
| `REMOTE_INFERENCE_API_KEY` | unset | Optional key read by the remote provider when `api_key_env` names it |

Device credentials are generated at registration as `eai_` + 43 base64url
characters, returned once, and stored as SHA-256 hex only. API keys are never
stored in SQLite: the `inference_providers` table stores only the name of an
environment variable.

## Checks

```sh
# Backend unit tests (Z-score detector, credential generation)
cd backend && cargo test

# Frontend typecheck and production build
cd frontend && npm run typecheck && npm run build

# Python syntax check
python3 -m py_compile sdk/python/eai_toolkit/*.py simulator/simulator/*.py \
  examples/temperature-anomaly/mock-remote-inference/server.py

# REST smoke test against a running backend
scripts/smoke-test.sh http://127.0.0.1:8080
```

## MVP limitations

- Trusted local network only: REST and WebSocket have no user authentication.
- Single backend instance; SQLite in WAL mode.
- Detector windows are in memory and restart in warm-up after a backend
  restart.
- No data retention policy; telemetry and anomaly tables grow with traffic.
- MQTT QoS 1 duplicates may create duplicate rows (no deduplication).
- Edge inference results are self-reported by the device and trusted after
  type validation.
- The ESP32 example compiles with ESP-IDF; runtime verification needs a board.
- Docker Compose and the ESP32 build are not tested in this repository's local
  checks unless Docker and ESP-IDF are installed.

## License

Apache License 2.0 — see [LICENSE.txt](LICENSE.txt).
