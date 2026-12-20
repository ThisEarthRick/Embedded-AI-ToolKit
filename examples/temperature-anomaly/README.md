# Temperature anomaly example

This example demonstrates the full telemetry → inference → dashboard flow with
the simulator and the optional mock remote inference server.

## 1. Start the platform

```sh
cd infrastructure
cp .env.example .env
# Edit .env and set MQTT_BACKEND_PASSWORD
docker compose up --build -d
# Optional: start the mock remote inference endpoint (Compose profile "demo")
docker compose --profile demo up -d mock-inference
```

Open <http://127.0.0.1:8080>.

## 2. Run the simulator

```sh
# From the repository root. Installs the SDK and simulator in editable mode.
python3 -m venv .venv
. .venv/bin/activate
pip install -e sdk/python -e simulator

python -m simulator --device-id sim-001 \
  --api-url http://127.0.0.1:8080 \
  --mqtt-host 127.0.0.1 --mqtt-port 1883 \
  --anomaly-every 30 --reconnect-every 120
```

On first start the simulator registers `sim-001` through the REST API and
stores its credential in `simulator/.state/sim-001.json` (ignored by git). The
backend returns the MQTT credential once; the simulator connects with it.

The simulator publishes temperature and humidity every 2 seconds, publishes an
edge Z-score result for each measurement, injects a high temperature every
30 seconds, and simulates a disconnect/reconnect every 2 minutes.

Open the dashboard:

- **Overview**: device counts and recent anomalies update live.
- **Devices → sim-001**: connection state, recent telemetry, charts, anomalies.
- **AI / Anomalies**: edge and local results side by side.

## 3. Send commands from the API

```sh
# Change the publish interval
curl -s -X POST http://127.0.0.1:8080/api/v1/devices/sim-001/commands \
  -H 'Content-Type: application/json' \
  -d '{"name":"set_interval","params":{"interval_ms":1000}}'

# Disable edge inference
curl -s -X POST http://127.0.0.1:8080/api/v1/devices/sim-001/commands \
  -H 'Content-Type: application/json' \
  -d '{"name":"set_edge_inference","params":{"enabled":false}}'

# Inject an abnormal temperature on the next sample
curl -s -X POST http://127.0.0.1:8080/api/v1/devices/sim-001/commands \
  -H 'Content-Type: application/json' \
  -d '{"name":"inject_anomaly","params":{"measurement":"temperature","value":50.0}}'
```

## 4. Test the remote provider with the mock endpoint

If `mock-inference` is running from Compose, it listens on
`http://mock-inference:8090/infer` from the backend container.

```sh
curl -s -X PATCH http://127.0.0.1:8080/api/v1/providers/remote \
  -H 'Content-Type: application/json' \
  -d '{"endpoint_url":"http://mock-inference:8090/infer","timeout_ms":5000,"enabled":true}'

curl -s -X PUT http://127.0.0.1:8080/api/v1/settings \
  -H 'Content-Type: application/json' \
  -d '{"anomaly_threshold":3.0,"anomaly_warmup_samples":20,"anomaly_window_size":100,"active_provider":"remote","device_offline_timeout_seconds":60}'

# Manual inference through the remote provider
curl -s -X POST http://127.0.0.1:8080/api/v1/inference \
  -H 'Content-Type: application/json' \
  -d '{"device_id":"sim-001","measurement_name":"temperature","value":50.0,"location":"remote"}'
```

For a local run without Docker, start the mock server directly:

```sh
python3 examples/temperature-anomaly/mock-remote-inference/server.py --port 8090
```

Then set `endpoint_url` to `http://127.0.0.1:8090/infer`.

If the remote provider references an API key environment variable (for example
`REMOTE_INFERENCE_API_KEY`), start the mock with `MOCK_API_KEY=secret` and pass
`REMOTE_INFERENCE_API_KEY=secret` to the backend environment. The key never
enters SQLite.

## 5. Local anomaly detection

`GET /api/v1/settings` shows `active_provider` (default `local`). With the
default settings, the first 20 samples per `(device_id, measurement_name)` are
warm-up (`score = 0.0`, `is_anomaly = false`). The 21st sample is scored against
the previous 20+ values with `z = (x - mean) / stddev` and flagged when
`abs(z) > 3`.

Sample payloads for manual MQTT publishing are in `sample-payloads/`.
