# Embedded AI Toolkit — API Reference

**Status:** Draft for approval
**Base path:** `/api/v1`
**Content type:** `application/json; charset=utf-8`

The backend serves this REST API, a WebSocket stream, and the built frontend on the same
origin. The contract covers the MVP only.

---

## 1. Conventions

- **Timestamps** are RFC 3339 strings in UTC. Responses always use UTC with milliseconds
  (`2026-12-15T10:00:00.000Z`). Requests accept any RFC 3339 offset and are normalized.
- **JSON field names** use `snake_case`.
- **No user authentication** in the MVP (trusted local network). Device credentials are
  issued only by `POST /devices`.
- **Pagination:** list endpoints accept `limit` and `offset` and return:

  ```json
  { "items": [ ... ], "limit": 100, "offset": 0 }
  ```

  `offset` defaults to 0. Limits have per-endpoint defaults and hard caps.
- **Time filters:** `from` and `to` are optional RFC 3339 values; both ends are
  inclusive. Invalid values return 400.
- **Booleans in query strings:** `true` / `false`.
- **IDs:** device IDs are strings; telemetry and anomaly IDs are positive integers.
- **Request size:** JSON request bodies are limited to 64 KiB (413 above that).

### 1.1 Error envelope

All non-2xx responses from REST handlers use:

```json
{
  "error": {
    "code": "validation_error",
    "message": "Request validation failed",
    "details": [
      { "field": "measurements.temperature", "message": "must be a finite number" }
    ]
  }
}
```

`details` is optional and may be omitted or empty.

| HTTP | `code` | Meaning |
|------|--------|---------|
| 400 | `validation_error` | Malformed JSON, bad query parameter, invalid field |
| 404 | `not_found` | Unknown route or unknown device |
| 409 | `conflict` | Device ID already exists |
| 413 | `payload_too_large` | Request body over limit |
| 422 | `unprocessable` | Valid JSON but semantically rejected (e.g., edge inference via REST, provider active when disabling) |
| 500 | `internal_error` | Unexpected server error |
| 502 | `inference_error` | Remote inference endpoint returned non-2xx or invalid body |
| 503 | `broker_unavailable` | MQTT broker disconnected or provisioning failed |
| 503 | `provider_unavailable` | Remote provider disabled, not configured, or missing API key env var |
| 504 | `inference_timeout` | Remote inference endpoint timed out |

---

## 2. Health

### `GET /api/v1/health`

No auth, no side effects. Checks the database with `SELECT 1`.

Response `200`:

```json
{ "status": "ok", "database": "ok" }
```

Database check fails → `503`:

```json
{ "error": { "code": "internal_error", "message": "database check failed" } }
```

---

## 3. Devices

### 3.1 Register a device

### `POST /api/v1/devices`

Request:

```json
{
  "device_id": "sim-001",
  "name": "Simulator 001",
  "device_type": "simulator",
  "platform": "python-3.12",
  "firmware_version": "0.1.0"
}
```

| Field | Type | Required | Rules |
|-------|------|----------|-------|
| `device_id` | string | yes | `^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$`, not `eai-backend` |
| `name` | string | yes | 1–128 characters |
| `device_type` | string | yes | `microcontroller`, `linux`, or `simulator` |
| `platform` | string | yes | 1–64 characters (e.g., `esp32`, `raspberry-pi`, `python-3.12`) |
| `firmware_version` | string | no | 1–64 characters; defaults to `null` |

Semantics:

1. Check the ID is unused (409 if it exists).
2. Provision the MQTT client and role (§`docs/MQTT_PROTOCOL.md` §2.5). If the broker is
   not connected or provisioning fails → 503 and no device is created.
3. Insert the device with `status = "offline"`, `last_seen = null`, and the SHA-256 hash
   of the new token.
4. Return the device and the plaintext credential **once**.

Response `201`:

```json
{
  "device": {
    "device_id": "sim-001",
    "name": "Simulator 001",
    "device_type": "simulator",
    "platform": "python-3.12",
    "firmware_version": "0.1.0",
    "created_at": "2026-12-15T09:55:00.000Z",
    "last_seen": null,
    "status": "offline"
  },
  "credential": "eai_Wm9v...43chars"
}
```

`credential` is the MQTT password for username `sim-001`. It cannot be retrieved again.
If the device must get a new token, delete and re-register it.

### 3.2 List devices

### `GET /api/v1/devices`

Optional query: `status=online|offline`. No pagination in the MVP (fleet size is small);
sorted by `created_at` ascending, then `device_id`.

Response `200`:

```json
{
  "items": [
    {
      "device_id": "sim-001",
      "name": "Simulator 001",
      "device_type": "simulator",
      "platform": "python-3.12",
      "firmware_version": "0.1.0",
      "created_at": "2026-12-15T09:55:00.000Z",
      "last_seen": "2026-12-15T10:00:00.000Z",
      "status": "online"
    }
  ]
}
```

### 3.3 Device details

### `GET /api/v1/devices/{device_id}`

Response `200`: the device object (same shape as in 3.1/3.2). `404` if unknown.

### 3.4 Delete a device

### `DELETE /api/v1/devices/{device_id}`

Semantics: revoke the broker client and role first (503 on failure), then delete the
device row. Foreign keys cascade to `telemetry` and `anomalies`. In-memory detector
windows for the device are dropped.

Response `204` with no body. `404` if unknown.

### 3.5 Send a command

### `POST /api/v1/devices/{device_id}/commands`

Request:

```json
{
  "name": "set_interval",
  "params": { "interval_ms": 2000 }
}
```

| Command | `params` |
|---------|----------|
| `set_interval` | `{"interval_ms": integer 100..60000}` |
| `set_edge_inference` | `{"enabled": boolean}` |
| `inject_anomaly` | `{"measurement": "<valid measurement name>", "value": "<finite number>"}` |

Validation: unknown device → 404; unknown command name or invalid `params` → 400. `params`
must be an object and is validated per command. Unknown extra keys are rejected.

The backend adds `command_id` (UUID v4) and `timestamp` (now), publishes to
`eai/devices/{device_id}/commands` with QoS 1, and returns 202. If the MQTT connection is
not ready → 503.

Response `202`:

```json
{
  "command_id": "4f1c2c7e-8a3d-4f5b-9f22-0d7d4e2a9b10",
  "name": "set_interval",
  "params": { "interval_ms": 2000 },
  "timestamp": "2026-12-15T10:01:00.000Z"
}
```

---

## 4. Telemetry

### `GET /api/v1/telemetry`

Query parameters:

| Name | Type | Default | Rules |
|------|------|---------|-------|
| `device_id` | string | none | Optional; unknown device still returns empty list |
| `measurement` | string | none | Optional exact match (for example `temperature`) |
| `from` | RFC 3339 | none | `timestamp >= from` |
| `to` | RFC 3339 | none | `timestamp <= to` |
| `order` | `asc` \| `desc` | `desc` | Sort by `timestamp`, tie-break `telemetry_id` |
| `limit` | integer | 500 | 1..5000 |
| `offset` | integer | 0 | ≥ 0 |

`from` newer than `to` → 400.

Response `200`:

```json
{
  "items": [
    {
      "telemetry_id": 1421,
      "device_id": "sim-001",
      "measurement_name": "temperature",
      "value": 23.5,
      "timestamp": "2026-12-15T10:00:00.000Z",
      "received_at": "2026-12-15T10:00:00.120Z"
    }
  ],
  "limit": 500,
  "offset": 0
}
```

Notes:

- One row per measurement value (a telemetry message with two measurements produces two
  rows, one per measurement).
- `timestamp` is device time; `received_at` is backend time.
- Charts call with `from`, `to`, and `order=asc`. "Recent measurements" uses the default
  `desc` order.

---

## 5. Anomaly / inference results

### `GET /api/v1/anomalies`

Returns stored inference results (normal and anomalous).

Query parameters:

| Name | Type | Default | Rules |
|------|------|---------|-------|
| `device_id` | string | none | Optional exact match |
| `measurement` | string | none | Optional exact match |
| `location` | `edge` \| `local` \| `remote` | none | Optional filter |
| `is_anomaly` | boolean | none | Optional filter; omitted returns both |
| `from` | RFC 3339 | none | `timestamp >= from` |
| `to` | RFC 3339 | none | `timestamp <= to` |
| `limit` | integer | 100 | 1..1000 |
| `offset` | integer | 0 | ≥ 0 |

Sorted by `timestamp` descending, tie-break `anomaly_id` descending. `from` newer than
`to` → 400; invalid `location` → 400.

Response `200`:

```json
{
  "items": [
    {
      "anomaly_id": 57,
      "device_id": "sim-001",
      "measurement_name": "temperature",
      "input_value": 50.0,
      "score": 6.81,
      "is_anomaly": true,
      "inference_location": "edge",
      "timestamp": "2026-12-15T10:00:05.000Z"
    }
  ],
  "limit": 100,
  "offset": 0
}
```

`score` is the signed Z-score as defined in `docs/ARCHITECTURE.md` §4.2. For edge
results it is the value reported by the device.

---

## 6. Inference request

### `POST /api/v1/inference`

Evaluate one value immediately with the local or remote provider and store the result.

Request:

```json
{
  "device_id": "sim-001",
  "measurement_name": "temperature",
  "value": 50.0,
  "location": "local"
}
```

| Field | Type | Required | Rules |
|-------|------|----------|-------|
| `device_id` | string | yes | Must be registered (404 if unknown) |
| `measurement_name` | string | yes | Valid measurement name |
| `value` | number | yes | Finite number |
| `location` | string | no | `local` or `remote`; default is the active provider setting |

Rules:

- `location: "edge"` → 422 (`unprocessable`): edge inference runs only on a device.
- `local`: evaluates the value against the current detector window for
  `(device_id, measurement_name)` **without appending** the value to the window. If the
  detector has not seen this key, it is in warm-up and returns `score = 0.0`,
  `is_anomaly = false`.
- `remote`: calls the configured HTTP endpoint (see §`docs/ARCHITECTURE.md` §4.3).
  Provider disabled or endpoint missing → 503; missing API key env var → 503; endpoint
  non-2xx or invalid body → 502; timeout → 504.
- Result timestamp is the current server time.
- The result is stored in `anomalies` with the selected `inference_location` and is
  broadcast to WebSocket clients.

Response `200`:

```json
{
  "anomaly_id": 58,
  "device_id": "sim-001",
  "measurement_name": "temperature",
  "input_value": 50.0,
  "score": 0.0,
  "is_anomaly": false,
  "inference_location": "local",
  "timestamp": "2026-12-15T10:02:00.000Z"
}
```

---

## 7. Dashboard overview

### `GET /api/v1/overview`

Aggregated data for the Overview page.

Response `200`:

```json
{
  "total_devices": 3,
  "online_devices": 1,
  "offline_devices": 2,
  "total_measurements": 1234,
  "recent_anomalies": [
    {
      "anomaly_id": 57,
      "device_id": "sim-001",
      "measurement_name": "temperature",
      "input_value": 50.0,
      "score": 6.81,
      "is_anomaly": true,
      "inference_location": "edge",
      "timestamp": "2026-12-15T10:00:05.000Z"
    }
  ]
}
```

- `total_devices = online_devices + offline_devices`.
- `total_measurements` is the total row count in `telemetry`.
- `recent_anomalies` contains the 10 most recent rows where `is_anomaly = true`, same
  shape and order as `GET /anomalies`.

---

## 8. Settings

Settings are persisted in the `settings` table. Values are validated on write.

### `GET /api/v1/settings`

Response `200`:

```json
{
  "anomaly_threshold": 3.0,
  "anomaly_warmup_samples": 20,
  "anomaly_window_size": 100,
  "active_provider": "local",
  "device_offline_timeout_seconds": 60
}
```

| Key | Type | Default | Rules |
|-----|------|---------|-------|
| `anomaly_threshold` | number | 3.0 | Finite, > 0, ≤ 1000 |
| `anomaly_warmup_samples` | integer | 20 | 1..1000 |
| `anomaly_window_size` | integer | 100 | ≥ `anomaly_warmup_samples`, ≤ 10000 |
| `active_provider` | string | `local` | `local` or `remote`; `remote` must be enabled and have `endpoint_url` |
| `device_offline_timeout_seconds` | integer | 60 | 5..3600 |

### `PUT /api/v1/settings`

Full replacement of all five keys. Missing or extra keys → 400. Values out of range or
`window_size < warmup_samples` → 400/422 with field details. Choosing `remote` while the
remote provider is disabled or has no endpoint → 422. Changes apply immediately:
detector settings update in memory (windows are trimmed if the size shrinks);
the offline sweeper reads the timeout on its next tick.

Request: same object as the `GET` response. Response `200`: updated settings object.

---

## 9. Inference providers

### `GET /api/v1/providers`

Response `200`:

```json
{
  "items": [
    {
      "name": "local",
      "kind": "local",
      "enabled": true,
      "endpoint_url": null,
      "api_key_env": null,
      "timeout_ms": null,
      "api_key_configured": false
    },
    {
      "name": "remote",
      "kind": "remote",
      "enabled": false,
      "endpoint_url": null,
      "api_key_env": null,
      "timeout_ms": 5000,
      "api_key_configured": false
    }
  ]
}
```

- `api_key_configured` is `true` when `api_key_env` is set and that environment variable
  exists and is non-empty in the backend process. The key value is never returned.
- The `local` provider is built-in and cannot be modified.

### `PATCH /api/v1/providers/remote`

Partial update of the remote provider. Fields omitted stay unchanged.

Request (any subset):

```json
{
  "endpoint_url": "http://mock-inference:8090/infer",
  "api_key_env": "REMOTE_INFERENCE_API_KEY",
  "timeout_ms": 5000,
  "enabled": true
}
```

Validation:

- `endpoint_url`: `http://` or `https://` URL, ≤ 512 characters, or `null`. Required
  (non-null) when enabling.
- `api_key_env`: `null` or environment variable name matching `^[A-Z][A-Z0-9_]{0,63}$`.
- `timeout_ms`: integer 100..30000.
- `enabled`: boolean. Setting `enabled = false` while `active_provider = "remote"` → 422.
- Unknown provider name → 404. Only `remote` is patchable; patching `local` returns 422.
  Unknown fields → 400.

Response `200`: the updated provider object (same shape as in `GET`).

---

## 10. WebSocket

### `GET /api/v1/ws`

Upgrade to WebSocket. The server sends JSON text frames. No client messages are
required; incoming text frames are ignored. Protocol-level ping/pong keeps the
connection alive (server pings every 30 s; clients reply per WebSocket standard).
There are no subscriptions in the MVP: every client receives every event, and the
frontend filters by `device_id`.

On connect, the server sends:

```json
{ "type": "hello", "data": { "protocol_version": 1 } }
```

### 10.1 Event frames

All frames use `{ "type": "<name>", "data": { ... } }`.

#### `telemetry`

One frame per inserted telemetry row (a two-measurement MQTT message produces two
frames):

```json
{
  "type": "telemetry",
  "data": {
    "telemetry_id": 1421,
    "device_id": "sim-001",
    "measurement_name": "temperature",
    "value": 23.5,
    "timestamp": "2026-12-15T10:00:00.000Z",
    "received_at": "2026-12-15T10:00:00.120Z"
  }
}
```

#### `device_status`

Sent when the device status changes or `last_seen`/`firmware_version` changes due to a
status message (for telemetry, the device object is sent when status flips to online;
`last_seen` updates are not streamed on every sample to reduce noise). Device object:

```json
{
  "type": "device_status",
  "data": {
    "device_id": "sim-001",
    "name": "Simulator 001",
    "device_type": "simulator",
    "platform": "python-3.12",
    "firmware_version": "0.1.0",
    "created_at": "2026-12-15T09:55:00.000Z",
    "last_seen": "2026-12-15T10:00:00.000Z",
    "status": "online"
  }
}
```

#### `anomaly`

Sent once per stored inference result (automatic local/remote result, edge result, or
manual inference result):

```json
{
  "type": "anomaly",
  "data": {
    "anomaly_id": 57,
    "device_id": "sim-001",
    "measurement_name": "temperature",
    "input_value": 50.0,
    "score": 6.81,
    "is_anomaly": true,
    "inference_location": "edge",
    "timestamp": "2026-12-15T10:00:05.000Z"
  }
}
```

#### `device_deleted`

Sent after a device is deleted:

```json
{ "type": "device_deleted", "data": { "device_id": "sim-001" } }
```

#### `resync`

If a client is too slow and the internal broadcast buffer overflows, the server sends:

```json
{ "type": "resync", "data": {} }
```

Clients should refetch REST data for the visible page. The connection stays open.

### 10.2 Client behavior (reference)

- Connect to `ws(s)://<host>/api/v1/ws`.
- Reconnect with backoff (1 s doubling to 30 s, with small jitter).
- After reconnect (and after `resync`), refetch the active page's REST data.
- Ignore unknown `type` values.

---

## 11. Static frontend

- `GET /` serves `index.html` from `FRONTEND_DIR` when configured.
- Static files (JS, CSS, assets) are served from the same directory.
- Unknown non-`/api` paths serve `index.html` (single-page app fallback).
- Unknown `/api/*` paths return the JSON error envelope (`404 not_found`).

---

## 12. Contract notes and limits

- API is single-instance and synchronous for local inference; remote inference can take
  up to `timeout_ms` (default 5 s).
- Device registration returns the credential once; there is no endpoint to read it again.
- Creating a device requires a connected MQTT broker (503 otherwise). Reading endpoints
  work without the broker.
- Unhandled server errors return a generic message; details stay in server logs.
