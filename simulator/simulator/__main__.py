"""Simulated device for the Embedded AI Toolkit MVP.

Features:
- registers itself through the REST API when no credential is stored yet;
- publishes temperature and humidity telemetry over MQTT;
- runs edge Z-score inference on every sample (toggle with set_edge_inference);
- reacts to set_interval, set_edge_inference, and inject_anomaly commands;
- can inject periodic anomalies and simulate disconnects/reconnects.
"""

from __future__ import annotations

import argparse
import json
import logging
import math
import os
import random
import sys
import time
from pathlib import Path
from typing import Any

# Allow running from the repository root without installing the SDK package.
try:
    import eai_toolkit  # noqa: F401
except ImportError:  # pragma: no cover - convenience fallback
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "sdk" / "python"))

from eai_toolkit import (
    ApiError,
    DeviceAlreadyExistsError,
    MqttDevice,
    ZScoreDetector,
    register_device,
    utc_now_rfc3339,
)

logger = logging.getLogger("eai.simulator")


class SimulatorConfig:
    def __init__(self, args: argparse.Namespace) -> None:
        self.api_url: str = args.api_url
        self.mqtt_host: str = args.mqtt_host
        self.mqtt_port: int = args.mqtt_port
        self.device_id: str = args.device_id
        self.name: str = args.name
        self.platform: str = args.platform
        self.firmware: str = args.firmware
        self.interval_ms: int = args.interval
        self.edge_inference: bool = args.edge_inference
        self.threshold: float = args.threshold
        self.warmup: int = args.warmup
        self.window: int = args.window
        self.anomaly_every: float = args.anomaly_every
        self.reconnect_every: float = args.reconnect_every
        self.state_file: Path = args.state_file or default_state_file(self.device_id)


def default_state_file(device_id: str) -> Path:
    return Path(__file__).resolve().parents[1] / ".state" / f"{device_id}.json"


def load_credential(path: Path) -> str | None:
    if not path.is_file():
        return None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    token = data.get("credential")
    return token if isinstance(token, str) and token else None


def save_credential(path: Path, device_id: str, credential: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps({"device_id": device_id, "credential": credential}, indent=2),
        encoding="utf-8",
    )
    try:
        os.chmod(path, 0o600)
    except OSError:
        pass


def resolve_credential(config: SimulatorConfig, token_arg: str | None) -> str:
    token = token_arg or os.environ.get("EAI_DEVICE_TOKEN") or load_credential(config.state_file)
    if token:
        return token

    try:
        result = register_device(
            config.api_url,
            config.device_id,
            config.name,
            "simulator",
            config.platform,
            config.firmware,
        )
    except DeviceAlreadyExistsError:
        raise SystemExit(
            f"Device '{config.device_id}' is already registered and no credential is available.\n"
            f"Pass --token, set EAI_DEVICE_TOKEN, or delete the device and register it again."
        ) from None
    except ApiError as error:
        raise SystemExit(f"Registration failed: {error}") from None

    save_credential(config.state_file, config.device_id, result.credential)
    print(f"Registered device '{config.device_id}'. Credential saved to {config.state_file}.")
    return result.credential


class Simulator:
    def __init__(self, config: SimulatorConfig, token: str) -> None:
        self.config = config
        self.running = True
        self.interval_ms = config.interval_ms
        self.edge_inference = config.edge_inference
        self.injected: dict[str, float] = {}
        self.detectors: dict[str, ZScoreDetector] = {
            name: ZScoreDetector(config.threshold, config.warmup, config.window)
            for name in ("temperature", "humidity")
        }
        self.started_at = time.monotonic()
        self.device = MqttDevice(
            device_id=config.device_id,
            token=token,
            host=config.mqtt_host,
            port=config.mqtt_port,
            firmware_version=config.firmware,
            on_command=self.handle_command,
        )

    def handle_command(self, name: str, params: dict[str, Any]) -> None:
        if name == "set_interval":
            interval = params.get("interval_ms")
            if isinstance(interval, int) and not isinstance(interval, bool) and 100 <= interval <= 60000:
                self.interval_ms = interval
                print(f"Command set_interval: interval now {interval} ms")
            else:
                print(f"Ignoring set_interval with invalid params: {params}")
        elif name == "set_edge_inference":
            enabled = params.get("enabled")
            if isinstance(enabled, bool):
                self.edge_inference = enabled
                print(f"Command set_edge_inference: edge inference {'enabled' if enabled else 'disabled'}")
            else:
                print(f"Ignoring set_edge_inference with invalid params: {params}")
        elif name == "inject_anomaly":
            measurement = params.get("measurement")
            value = params.get("value")
            if (
                isinstance(measurement, str)
                and measurement
                and isinstance(value, (int, float))
                and not isinstance(value, bool)
                and math.isfinite(float(value))
            ):
                self.injected[measurement] = float(value)
                print(f"Command inject_anomaly: next '{measurement}' value will be {value}")
            else:
                print(f"Ignoring inject_anomaly with invalid params: {params}")
        else:
            print(f"Ignoring unknown command: {name}")

    def normal_values(self) -> dict[str, float]:
        phase = (time.monotonic() - self.started_at) / 60.0
        temperature = 23.5 + 1.2 * math.sin(phase) + random.uniform(-0.3, 0.3)
        humidity = 45.0 + 3.0 * math.cos(phase * 0.8) + random.uniform(-0.8, 0.8)
        return {"temperature": round(temperature, 2), "humidity": round(humidity, 2)}

    def publish_sample(self, timestamp: str | None = None) -> None:
        measurements = self.normal_values()
        for name, value in self.injected.items():
            measurements[name] = value
        self.injected.clear()

        ts = timestamp or utc_now_rfc3339()
        self.device.publish_telemetry(measurements, timestamp=ts)

        if not self.edge_inference:
            return
        for name, value in measurements.items():
            detector = self.detectors.setdefault(
                name,
                ZScoreDetector(self.config.threshold, self.config.warmup, self.config.window),
            )
            score, is_anomaly = detector.update(value)
            self.device.publish_edge_inference(name, value, score, is_anomaly, timestamp=ts)
            if is_anomaly:
                print(
                    f"Edge anomaly on {name}: value={value} score={score:.2f} "
                    f"({self.device.device_id})"
                )

    def run(self) -> None:
        self.device.connect()
        if not self.device.wait_connected(timeout=10.0):
            self.device.disconnect(graceful=False)
            raise SystemExit(
                f"Could not connect to MQTT broker at {self.config.mqtt_host}:{self.config.mqtt_port}"
            )

        print(
            f"Simulator '{self.config.device_id}' connected to "
            f"{self.config.mqtt_host}:{self.config.mqtt_port}; "
            f"interval={self.interval_ms} ms, edge_inference={self.edge_inference}"
        )

        now = time.monotonic()
        next_anomaly = now + self.config.anomaly_every if self.config.anomaly_every > 0 else None
        next_reconnect = (
            now + self.config.reconnect_every if self.config.reconnect_every > 0 else None
        )

        try:
            while self.running:
                now = time.monotonic()
                if next_anomaly is not None and now >= next_anomaly:
                    spike = round(23.5 + 15.0 + random.uniform(0.0, 5.0), 2)
                    self.injected["temperature"] = spike
                    print(f"Scheduled anomaly injection: temperature={spike}")
                    next_anomaly = now + self.config.anomaly_every

                if next_reconnect is not None and now >= next_reconnect:
                    self.simulate_reconnect()
                    next_reconnect = time.monotonic() + self.config.reconnect_every
                    continue

                self.publish_sample()
                time.sleep(self.interval_ms / 1000.0)
        except KeyboardInterrupt:
            print("\nStopping simulator…")
        finally:
            self.device.disconnect(graceful=True)

    def simulate_reconnect(self) -> None:
        duration = 3.0
        print(f"Simulating disconnect for {duration:.0f} s…")
        self.device.disconnect(graceful=True)
        end = time.monotonic() + duration
        while self.running and time.monotonic() < end:
            time.sleep(0.1)
        if not self.running:
            return
        self.device.connect()
        if self.device.wait_connected(timeout=10.0):
            print("Reconnected and published online status.")
        else:
            print("Reconnect failed; will retry on next cycle.")


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Embedded AI Toolkit device simulator")
    parser.add_argument("--api-url", default="http://127.0.0.1:8080")
    parser.add_argument("--mqtt-host", default="127.0.0.1")
    parser.add_argument("--mqtt-port", type=int, default=1883)
    parser.add_argument("--device-id", default="sim-001")
    parser.add_argument("--name", default="Simulator 001")
    parser.add_argument("--platform", default="python-3.12")
    parser.add_argument("--firmware", default="0.1.0")
    parser.add_argument("--token", default=None, help="Device token (else env or state file)")
    parser.add_argument("--state-file", type=Path, default=None)
    parser.add_argument("--interval", type=int, default=2000, help="Telemetry interval in ms")
    parser.add_argument(
        "--edge-inference",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="Run edge Z-score inference and publish results (default: enabled)",
    )
    parser.add_argument("--threshold", type=float, default=3.0)
    parser.add_argument("--warmup", type=int, default=20)
    parser.add_argument("--window", type=int, default=100)
    parser.add_argument(
        "--anomaly-every",
        type=float,
        default=0.0,
        help="Inject an abnormal temperature every N seconds (0 = disabled)",
    )
    parser.add_argument(
        "--reconnect-every",
        type=float,
        default=0.0,
        help="Simulate a disconnect/reconnect every N seconds (0 = disabled)",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    logging.basicConfig(level=logging.WARNING, format="%(levelname)s %(name)s: %(message)s")
    args = parse_args(argv)
    config = SimulatorConfig(args)
    token = resolve_credential(config, args.token)
    simulator = Simulator(config, token)
    simulator.run()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
