# Device simulator

The simulator is a Python application built on the Python SDK. It proves the
hardware-independent flows: registration, MQTT authentication, status, telemetry,
commands, edge inference, anomaly injection, and disconnect/reconnect.

## Install

From the repository root:

```sh
python3 -m venv .venv
. .venv/bin/activate
pip install -e sdk/python -e simulator
```

## Run

```sh
python -m simulator --device-id sim-001 \
  --api-url http://127.0.0.1:8080 \
  --mqtt-host 127.0.0.1 --mqtt-port 1883 \
  --anomaly-every 30 --reconnect-every 120
```

On first start, the simulator registers the device through
`POST /api/v1/devices` and saves the credential in
`simulator/.state/<device_id>.json` (ignored by git). To reuse an existing
credential, pass `--token`, set `EAI_DEVICE_TOKEN`, or delete and re-register
the device.

Run without installing the packages (only `paho-mqtt` must be available):

```sh
python3 simulator/simulator/__main__.py --help
```

## Options

| Option | Default | Description |
|--------|---------|-------------|
| `--api-url` | `http://127.0.0.1:8080` | Backend REST base URL |
| `--mqtt-host` / `--mqtt-port` | `127.0.0.1` / `1883` | MQTT broker |
| `--device-id` | `sim-001` | Device ID (MQTT client ID and username) |
| `--interval` | `2000` | Telemetry interval in ms (changed by `set_interval`) |
| `--edge-inference` / `--no-edge-inference` | enabled | Publish edge Z-score results |
| `--threshold` / `--warmup` / `--window` | `3.0` / `20` / `100` | Edge detector settings |
| `--anomaly-every` | `0` | Inject an abnormal temperature every N seconds |
| `--reconnect-every` | `0` | Simulate disconnect/reconnect every N seconds |
| `--token` | env / state file | Device credential |

## Commands

The simulator handles:

- `set_interval`: `{"interval_ms": 100..60000}`
- `set_edge_inference`: `{"enabled": true|false}`
- `inject_anomaly`: `{"measurement": "temperature", "value": 50.0}`

Unknown commands and invalid parameters are ignored.
