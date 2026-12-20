#!/usr/bin/env python3
"""Mock remote inference endpoint for offline acceptance testing.

Implements the remote HTTP contract from docs/ARCHITECTURE.md section 4.3:

    POST /infer
    Authorization: Bearer <MOCK_API_KEY>   (only if MOCK_API_KEY is set)
    request:  {"device_id", "measurement_name", "value", "timestamp"}
    response: {"score": <float>, "is_anomaly": <bool>}

Uses the same Z-score algorithm as the backend (window 100, warm-up 20,
threshold 3.0) with a separate detector per (device_id, measurement_name).
Only the Python standard library is required.
"""

from __future__ import annotations

import argparse
import json
import logging
import math
import os
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

# Import the SDK detector from the repository when running the script directly.
try:
    from eai_toolkit.zscore import ZScoreDetector
except ImportError:  # pragma: no cover - direct script fallback
    sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "sdk" / "python"))
    from eai_toolkit.zscore import ZScoreDetector

MAX_BODY_BYTES = 16 * 1024
logger = logging.getLogger("eai.mock-inference")


class InferenceState:
    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._detectors: dict[tuple[str, str], ZScoreDetector] = {}

    def infer(self, device_id: str, measurement_name: str, value: float) -> tuple[float, bool]:
        key = (device_id, measurement_name)
        with self._lock:
            detector = self._detectors.get(key)
            if detector is None:
                detector = ZScoreDetector(threshold=3.0, warmup_samples=20, window_size=100)
                self._detectors[key] = detector
            return detector.update(value)


class MockInferenceHandler(BaseHTTPRequestHandler):
    server_version = "EAI-MockInference/0.1"
    state: InferenceState
    api_key: str | None = None

    def _send_json(self, status: int, payload: dict[str, Any]) -> None:
        body = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:  # noqa: N802 - BaseHTTPRequestHandler API
        if self.path == "/health":
            self._send_json(200, {"status": "ok"})
        else:
            self._send_json(404, {"error": {"code": "not_found", "message": "Unknown route"}})

    def do_POST(self) -> None:  # noqa: N802 - BaseHTTPRequestHandler API
        if self.path != "/infer":
            self._send_json(404, {"error": {"code": "not_found", "message": "Unknown route"}})
            return

        if self.api_key:
            header = self.headers.get("Authorization", "")
            if header != f"Bearer {self.api_key}":
                self._send_json(
                    401,
                    {"error": {"code": "unauthorized", "message": "Invalid or missing API key"}},
                )
                return

        try:
            length = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            length = 0
        if length <= 0 or length > MAX_BODY_BYTES:
            self._send_json(
                400, {"error": {"code": "validation_error", "message": "Invalid body size"}}
            )
            return

        try:
            payload = json.loads(self.rfile.read(length).decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError):
            self._send_json(
                400, {"error": {"code": "validation_error", "message": "Body is not valid JSON"}}
            )
            return

        if not isinstance(payload, dict):
            self._send_json(
                400, {"error": {"code": "validation_error", "message": "Body must be an object"}}
            )
            return

        device_id = payload.get("device_id")
        measurement_name = payload.get("measurement_name")
        value = payload.get("value")
        timestamp = payload.get("timestamp")
        if (
            not isinstance(device_id, str)
            or not device_id
            or not isinstance(measurement_name, str)
            or not measurement_name
            or not isinstance(timestamp, str)
            or isinstance(value, bool)
            or not isinstance(value, (int, float))
            or not math.isfinite(float(value))
        ):
            self._send_json(
                400,
                {
                    "error": {
                        "code": "validation_error",
                        "message": "Expected device_id, measurement_name, finite value, timestamp",
                    }
                },
            )
            return

        score, is_anomaly = self.state.infer(device_id, measurement_name, float(value))
        logger.info(
            "infer device=%s measurement=%s score=%.3f anomaly=%s",
            device_id,
            measurement_name,
            score,
            is_anomaly,
        )
        self._send_json(200, {"score": score, "is_anomaly": is_anomaly})

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
        logger.debug("%s - %s", self.address_string(), format % args)


def main() -> int:
    parser = argparse.ArgumentParser(description="Mock remote inference server")
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=int(os.environ.get("PORT", "8090")))
    parser.add_argument(
        "--api-key",
        default=os.environ.get("MOCK_API_KEY"),
        help="Require Authorization: Bearer <key> when set (or MOCK_API_KEY env)",
    )
    args = parser.parse_args()

    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    handler_cls = type(
        "ConfiguredMockInferenceHandler",
        (MockInferenceHandler,),
        {"state": InferenceState(), "api_key": args.api_key},
    )
    server = ThreadingHTTPServer((args.host, args.port), handler_cls)
    logger.info("Mock inference server listening on http://%s:%s/infer", args.host, args.port)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
