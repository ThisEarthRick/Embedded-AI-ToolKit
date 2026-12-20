#!/usr/bin/env bash
# Minimal REST smoke test against a running backend.
# Usage: scripts/smoke-test.sh [API_URL]
set -euo pipefail

API_URL="${1:-http://127.0.0.1:8080}"
DEVICE_ID="smoke-$(date +%s)"

echo "Health check..."
curl -fsS "$API_URL/api/v1/health"
echo

echo "Settings..."
curl -fsS "$API_URL/api/v1/settings"
echo

echo "Providers..."
curl -fsS "$API_URL/api/v1/providers"
echo

echo "Register device $DEVICE_ID..."
REGISTER_RESPONSE=$(curl -fsS -X POST "$API_URL/api/v1/devices" \
  -H 'Content-Type: application/json' \
  -d "{\"device_id\":\"$DEVICE_ID\",\"name\":\"Smoke device\",\"device_type\":\"simulator\",\"platform\":\"smoke-test\",\"firmware_version\":\"0.1.0\"}")
echo "$REGISTER_RESPONSE" | sed -E 's/("credential":"eai_)[^"]+/\1***/'
echo

echo "Manual local inference (warm-up expected: score 0, not an anomaly)..."
curl -fsS -X POST "$API_URL/api/v1/inference" \
  -H 'Content-Type: application/json' \
  -d "{\"device_id\":\"$DEVICE_ID\",\"measurement_name\":\"temperature\",\"value\":50.0,\"location\":\"local\"}"
echo

echo "Overview..."
curl -fsS "$API_URL/api/v1/overview"
echo

echo "Delete device..."
curl -fsS -o /dev/null -w "HTTP %{http_code}\n" -X DELETE "$API_URL/api/v1/devices/$DEVICE_ID"
echo "Smoke test finished."
