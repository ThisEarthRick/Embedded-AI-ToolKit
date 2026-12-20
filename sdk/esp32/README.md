# ESP32 SDK example (ESP-IDF)

Minimal ESP-IDF 5.x C++ example that implements the same device contract as
the Python SDK and simulator:

- connects to Wi-Fi and synchronizes time with SNTP;
- connects to MQTT with client ID = username = device ID, token as password,
  clean session, keep-alive 30 s, and a retained `offline` Last Will on
  `eai/devices/{device_id}/status`;
- subscribes to `eai/devices/{device_id}/commands`;
- publishes retained `online` status and telemetry (`temperature`, `humidity`);
- runs the Z-score detector locally and publishes edge results to
  `eai/devices/{device_id}/inference`;
- handles `set_interval` and `set_edge_inference`; unknown commands are ignored.

## Build

Requires ESP-IDF 5.x (for example 5.1 or newer) installed and exported.

```sh
cd sdk/esp32
idf.py set-target esp32
idf.py menuconfig
# Open "Embedded AI Toolkit Example" and set:
#   Wi-Fi SSID / password
#   MQTT broker URI (for example mqtt://192.168.1.10:1883)
#   Device ID (for example esp32-001)
#   Device token returned once by POST /api/v1/devices
idf.py build
```

Credentials are stored only in the local `sdkconfig` file, which is ignored by
git. Do not commit `sdkconfig`.

## Flash and run

```sh
idf.py -p /dev/ttyUSB0 flash monitor
```

Register the device first (dashboard or API) and use the returned credential as
the device token:

```sh
curl -s -X POST http://127.0.0.1:8080/api/v1/devices \
  -H 'Content-Type: application/json' \
  -d '{"device_id":"esp32-001","name":"ESP32 001","device_type":"microcontroller","platform":"esp32","firmware_version":"0.1.0"}'
```

Runtime testing requires an ESP32 board and Wi-Fi access to the broker. The
JSON contract and Z-score behavior are covered without hardware by the
simulator (`simulator/`) and the Python SDK (`sdk/python/`).
