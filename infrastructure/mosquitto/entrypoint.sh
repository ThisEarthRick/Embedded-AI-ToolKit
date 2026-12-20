#!/bin/sh
# Starts Mosquitto with dynamic security. On first start, creates the
# dynamic-security.json file with the backend admin account from the
# MQTT_BACKEND_PASSWORD environment variable.
set -eu

DATA_DIR=/mosquitto/data
mkdir -p "$DATA_DIR"

if [ ! -f "$DATA_DIR/dynamic-security.json" ]; then
  if [ -z "${MQTT_BACKEND_PASSWORD:-}" ]; then
    echo "MQTT_BACKEND_PASSWORD is required" >&2
    exit 1
  fi
  echo "Initializing Mosquitto dynamic security..."
  mosquitto_ctrl dynsec init "$DATA_DIR/dynamic-security.json" eai-backend "$MQTT_BACKEND_PASSWORD"
fi

# Best effort: when the container starts as root, let the mosquitto user own
# the persistence directory. When it already runs as mosquitto, ignore errors.
chown -R mosquitto:mosquitto "$DATA_DIR" 2>/dev/null || true

exec mosquitto -c /mosquitto/config/mosquitto.conf
