# Embedded AI Toolkit — MQTT Protocol

**Status:** Draft for approval
**Protocol version:** 1 (MVP)
**Broker:** Eclipse Mosquitto 2.0.x
**Transport:** MQTT v3.1.1, plain TCP port 1883 (local network)

This document defines topics, authentication, payload schemas, validation rules, and
provisioning for device communication. All payloads are UTF-8 JSON.

---

## 1. Topic tree

All device traffic is under `eai/devices/{device_id}/`.

| Topic | Direction | QoS | Retain | Purpose |
|-------|-----------|-----|--------|---------|
| `eai/devices/{device_id}/telemetry` | device → backend | 1 | no | Measurements |
| `eai/devices/{device_id}/status` | device → backend | 1 | yes | Connection state (online/offline) |
| `eai/devices/{device_id}/inference` | device → backend | 1 | no | Edge inference results |
| `eai/devices/{device_id}/commands` | backend → device | 1 | no | Commands from the platform |

Broker control plane (backend only, never devices):

| Topic | Direction | Purpose |
|-------|-----------|---------|
| `$CONTROL/dynamic-security/v1` | backend → broker | Dynamic security commands |
| `$CONTROL/dynamic-security/v1/response` | broker → backend | Command responses |

`device_id` rules: `^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$`, registered in the platform before
the first MQTT message, and not the reserved value `eai-backend`.

The backend subscribes to:

```
eai/devices/+/telemetry
eai/devices/+/status
eai/devices/+/inference
```

`+` never matches `$`-prefixed topics, so devices cannot reach control topics.

---

## 2. Authentication and authorization

### 2.1 Device credentials

- On `POST /api/v1/devices`, the backend generates a random token:
  `eai_` + 43 base64url characters (32 random bytes).
- The token is returned once in the API response and never stored in plaintext.
  `devices.credential_hash` stores its hex SHA-256.
- The backend provisions a broker account through the dynamic security control API:

  ```
  createClient   username = device_id, password = token, clientid = device_id
  createRole     role = "device-<device_id>"
  addRoleACL     role device-<device_id>, scoped to this device's topics (see 2.3)
  addClientRole  username = device_id, role = device-<device_id>
  ```

- Devices connect with:

  | MQTT CONNECT field | Value |
  |--------------------|-------|
  | Client ID | `device_id` |
  | Username | `device_id` |
  | Password | issued token |
  | Keep alive | 30 s (recommended) |
  | Clean session | true |
  | Will (LWT) | topic `eai/devices/{device_id}/status`, payload `offline` JSON (§4.2), QoS 1, retain true |

- On `DELETE /api/v1/devices/{device_id}`, the backend deletes the broker client and
  role before deleting the database row.
- Re-registering a device ID replaces the broker client and role with a new token.
- Tokens, passwords, and the broker admin credential are never logged.

### 2.2 Backend client

- Client ID `eai-backend`, username `eai-backend`, password from
  `MQTT_BACKEND_PASSWORD`.
- Clean session false (the broker keeps the subscription session while the backend
  restarts).
- Authenticated as a dynamic security admin client with full access, including the
  `$CONTROL` topic. Only the backend uses this account.

### 2.3 Access control matrix

| Client | Publish allowed | Subscribe allowed |
|--------|-----------------|-------------------|
| `eai-backend` | `eai/devices/+/commands`, `$CONTROL/#` | `eai/devices/+/telemetry`, `eai/devices/+/status`, `eai/devices/+/inference`, `$CONTROL/#` |
| device `X` | `eai/devices/X/telemetry`, `eai/devices/X/status`, `eai/devices/X/inference` | `eai/devices/X/commands` |

Device ACLs use a per-device role with literal topic strings (no `%u`/`%c` substitution).
Anonymous connections are disabled (`allow_anonymous false`).

### 2.4 Broker bootstrap

- Mosquitto configuration:

  ```conf
  listener 1883
  allow_anonymous false
  plugin /usr/lib/mosquitto_dynamic_security.so
  plugin_opt_config_file /mosquitto/data/dynamic-security.json
  persistence true
  persistence_location /mosquitto/data/
  ```

- Mosquitto's official image (`eclipse-mosquitto:2.0.18`) installs the plugin at the
  path above. If the config file is missing, the container entrypoint creates it with:

  ```
  mosquitto_ctrl dynsec init /mosquitto/data/dynamic-security.json eai-backend "$MQTT_BACKEND_PASSWORD"
  ```

  The resulting admin client manages clients and roles through the control API.
- Dynamic security state persists in the `mosquitto-data` volume. The SQLite database
  is the source of truth for registered devices; a broker account exists only for
  registered devices.
- For local troubleshooting only, a documented dev configuration may set
  `allow_anonymous true` and omit the plugin. This mode is not used in Compose and
  disables device authentication.

### 2.5 Provisioning messages (backend → broker)

Request (QoS 1, not retained):

```json
{
  "commands": [
    { "command": "createClient", "username": "sim-001", "password": "<token>", "clientid": "sim-001" },
    { "command": "createRole", "rolename": "device-sim-001" },
    { "command": "addRoleACL", "rolename": "device-sim-001", "acltype": "publishClientSend", "topic": "eai/devices/sim-001/telemetry", "allow": true },
    { "command": "addRoleACL", "rolename": "device-sim-001", "acltype": "publishClientSend", "topic": "eai/devices/sim-001/status", "allow": true },
    { "command": "addRoleACL", "rolename": "device-sim-001", "acltype": "publishClientSend", "topic": "eai/devices/sim-001/inference", "allow": true },
    { "command": "addRoleACL", "rolename": "device-sim-001", "acltype": "subscribeLiteral", "topic": "eai/devices/sim-001/commands", "allow": true },
    { "command": "addRoleACL", "rolename": "device-sim-001", "acltype": "publishClientReceive", "topic": "eai/devices/sim-001/commands", "allow": true },
    { "command": "addClientRole", "username": "sim-001", "rolename": "device-sim-001" }
  ]
}
```

The backend waits for the response on `$CONTROL/dynamic-security/v1/response` (for
example, `createClient` returns `{"command":"createClient","data":{"username":"sim-001"}}`
or an error object). If the broker reports an error or does not respond within 5 s, the
API call fails with 503. If a client already exists for a re-registration, the backend
first removes it (`deleteClient`) and removes its old role (`deleteRole`), ignoring
"not found" errors.

Deletion uses `deleteClient` and `deleteRole` for the device. Exact response field names
must be checked against the Mosquitto 2.0 dynamic security schema during implementation;
the backend treats any command error entry as failure.

---

## 3. General payload rules

All messages must satisfy these rules:

1. Payload is a JSON object, maximum 16 KiB (16384 bytes) and at most 32 measurements.
2. `device_id` is present and equals the `{device_id}` topic segment.
3. The device is registered in the database. Unknown devices are dropped.
4. Timestamps are RFC 3339 strings. The backend converts them to UTC and rejects any
   timestamp more than 5 minutes ahead of its own clock. Past timestamps are accepted.
5. Numbers must be finite JSON numbers. Strings, booleans, `null`, arrays, and objects
   are invalid where a number is expected.
6. Unknown JSON fields are ignored (forward compatibility). Required fields may not be
   missing or null unless stated.
7. Measurement names match `^[A-Za-z0-9_.-]{1,64}$`.
8. Invalid or unauthorized messages are dropped. The backend logs a warning with the
   topic, device ID, and reason (never credentials). There is no error reply topic in the
   MVP.

---

## 4. Payload schemas

### 4.1 Telemetry

Topic: `eai/devices/{device_id}/telemetry`
Direction: device → backend | QoS 1 | Retain: no

```json
{
  "device_id": "sim-001",
  "timestamp": "2026-12-15T10:00:00.000Z",
  "measurements": {
    "temperature": 23.5,
    "humidity": 45.2
  }
}
```

| Field | Type | Required | Rules |
|-------|------|----------|-------|
| `device_id` | string | yes | Matches topic segment and a registered device |
| `timestamp` | string | yes | RFC 3339; not more than 5 min in the future |
| `measurements` | object | yes | 1–32 entries; keys are measurement names; values are finite numbers |

Semantics:

- Each measurement becomes one `telemetry` row with the payload timestamp and the
  backend `received_at` time.
- Any accepted telemetry message marks the device `online` and updates `last_seen` to
  the backend receipt time.
- The active backend inference provider (`local` or `remote`) evaluates each measurement
  and records an `anomalies` row.

### 4.2 Status

Topic: `eai/devices/{device_id}/status`
Direction: device → backend | QoS 1 | Retain: yes

```json
{
  "device_id": "sim-001",
  "status": "online",
  "timestamp": "2026-12-15T10:00:00.000Z",
  "firmware_version": "0.1.0"
}
```

| Field | Type | Required | Rules |
|-------|------|----------|-------|
| `device_id` | string | yes | Matches topic segment and a registered device |
| `status` | string | yes | `"online"` or `"offline"` |
| `timestamp` | string | yes | RFC 3339; not more than 5 min in the future |
| `firmware_version` | string | no | 1–64 characters; updates `devices.firmware_version` if present |

Semantics:

- `online` sets `status = "online"`; `offline` sets `status = "offline"`. The backend
  sets `last_seen` to its **receipt time** (the payload timestamp is validated but not
  used for `last_seen`, because an LWT timestamp is fixed at connect time).
- Status messages are retained by the broker. On backend startup, the broker delivers
  the latest retained status for each device.
- The Last Will and Testament (LWT) is registered at CONNECT time with this payload:

  ```json
  { "device_id": "sim-001", "status": "offline", "timestamp": "2026-12-15T10:00:00.000Z" }
  ```

  The device should use its connect-time timestamp. The backend uses receipt time.
  If a device disconnects gracefully, it should publish this `offline` payload itself
  before disconnecting.
- Offline sweeper: if an `online` device has no message (telemetry, status, or
  inference) for `device_offline_timeout_seconds` (default 60 s), the backend sets it
  `offline` and broadcasts the change.

### 4.3 Edge inference result

Topic: `eai/devices/{device_id}/inference`
Direction: device → backend | QoS 1 | Retain: no

```json
{
  "device_id": "sim-001",
  "measurement_name": "temperature",
  "input_value": 50.0,
  "score": 6.81,
  "is_anomaly": true,
  "inference_location": "edge",
  "timestamp": "2026-12-15T10:00:05.000Z"
}
```

| Field | Type | Required | Rules |
|-------|------|----------|-------|
| `device_id` | string | yes | Matches topic segment and a registered device |
| `measurement_name` | string | yes | Valid measurement name |
| `input_value` | number | yes | Finite number |
| `score` | number | yes | Finite number (signed Z-score) |
| `is_anomaly` | boolean | yes | — |
| `inference_location` | string | yes | Must be `"edge"` on this topic |
| `timestamp` | string | yes | RFC 3339; not more than 5 min in the future |

Semantics:

- Stored in `anomalies` with `inference_location = 'edge'` and the payload timestamp.
- The backend trusts the device's `score` and `is_anomaly` (documented MVP boundary) but
  validates all types and bounds.
- The backend does not re-run local detection on edge results.
- Edge results are accepted regardless of the active server provider.

### 4.4 Commands

Topic: `eai/devices/{device_id}/commands`
Direction: backend → device | QoS 1 | Retain: no

```json
{
  "command_id": "4f1c2c7e-8a3d-4f5b-9f22-0d7d4e2a9b10",
  "name": "set_interval",
  "params": {
    "interval_ms": 2000
  },
  "timestamp": "2026-12-15T10:01:00.000Z"
}
```

| Field | Type | Required | Rules |
|-------|------|----------|-------|
| `command_id` | string | yes | UUID v4 from the backend |
| `name` | string | yes | One of the command names below |
| `params` | object | yes | Schema depends on `name` |
| `timestamp` | string | yes | Backend issue time, RFC 3339 |

Commands are issued by `POST /api/v1/devices/{device_id}/commands` (see `docs/API.md`).
The backend validates the command and parameters before publishing. If the MQTT
connection is not ready, the API returns 503.

Command set (MVP):

| `name` | `params` | Meaning |
|--------|----------|---------|
| `set_interval` | `{"interval_ms": integer 100..60000}` | Change telemetry publish interval |
| `set_edge_inference` | `{"enabled": boolean}` | Enable/disable edge inference publishing |
| `inject_anomaly` | `{"measurement": "<measurement name>", "value": "<finite number>"}` | Simulator: publish this abnormal value as the next sample for that measurement |

Device rules:

- Devices ignore unknown command names and malformed parameters (log locally, stay
  connected).
- There is no command acknowledgement topic in the MVP. Devices report effects through
  status, telemetry, or inference messages.
- ESP32 devices may support only a subset (`set_interval`); unknown commands are ignored.

---

## 5. Message flows

### 5.1 Device joins

1. Device is registered through the API (dashboard, SDK, or simulator startup). The
   caller stores the returned credential.
2. Device connects to MQTT with username `device_id`, password token, clean session
   true, and LWT to its status topic (retained `offline`).
3. Device publishes retained `status` = `online`.
4. Device subscribes to `eai/devices/{device_id}/commands`.
5. Device publishes telemetry and optional edge inference results.

### 5.2 Normal telemetry with server inference

1. Device publishes telemetry (QoS 1).
2. Backend validates and commits telemetry, sets device `online`/`last_seen`.
3. Backend evaluates with the active provider:
   - `local`: inline before commit; anomaly row is stored in the same transaction.
   - `remote`: after commit, a remote job is queued; the result is stored when it
     returns, or the error is logged.
4. Backend broadcasts `telemetry` (and `anomaly`) WebSocket events.

### 5.3 Device disconnects

- Graceful: device publishes retained `status` = `offline`, then disconnects.
- Unplanned: broker publishes the retained LWT (`offline`).
- Missed cases (network blackhole without broker detection, backend restart): the
  offline sweeper sets `offline` after the offline timeout with no messages.

### 5.4 Reconnect

- Device reconnects with the same credentials, publishes retained `online`, and resumes
  telemetry. The broker delivers queued QoS 1 commands only if the device used a
  persistent session; the MVP SDKs use clean sessions, so commands sent while offline
  are not queued for devices. The API still returns 202 because publication succeeded
  to the broker; this is an accepted MVP limitation.

---

## 6. Duplicate and ordering rules

- QoS 1 means at-least-once delivery. Duplicates may create duplicate telemetry or
  anomaly rows. The MVP does not deduplicate.
- The backend processes messages in broker delivery order. Local detector state follows
  that order.
- Telemetry timestamps can be out of order across devices or after reconnects. Queries
  order by `timestamp` and break ties by row ID.

---

## 7. Quick test examples

With `mosquitto_pub`/`mosquitto_sub` (replace credentials and IDs; prefer storing the
device token in a shell variable and not in shell history):

```sh
# Telemetry (device sim-001)
mosquitto_pub -h 127.0.0.1 -p 1883 -u sim-001 -P "$DEVICE_TOKEN" -q 1 \
  -t eai/devices/sim-001/telemetry \
  -m '{"device_id":"sim-001","timestamp":"2026-12-15T10:00:00Z","measurements":{"temperature":23.5,"humidity":45.2}}'

# Status online
mosquitto_pub -h 127.0.0.1 -p 1883 -u sim-001 -P "$DEVICE_TOKEN" -q 1 -r \
  -t eai/devices/sim-001/status \
  -m '{"device_id":"sim-001","status":"online","timestamp":"2026-12-15T10:00:00Z"}'

# Subscribe to commands as the device
mosquitto_sub -h 127.0.0.1 -p 1883 -u sim-001 -P "$DEVICE_TOKEN" -q 1 \
  -t eai/devices/sim-001/commands
```
