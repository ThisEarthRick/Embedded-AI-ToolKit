"""MQTT device client implementing docs/MQTT_PROTOCOL.md."""

from __future__ import annotations

import json
import logging
import threading
from collections.abc import Callable, Mapping
from typing import Any

try:
    import paho.mqtt.client as mqtt
except ImportError:  # allows importing the package without paho-mqtt installed
    mqtt = None  # type: ignore[assignment]

from .zscore import utc_now_rfc3339

logger = logging.getLogger(__name__)

CommandHandler = Callable[[str, dict[str, Any]], None]


class MqttDevice:
    """Device side of the EAI MQTT contract.

    Connects with clean session, username=device_id, password=token, and a
    retained offline Last Will on the status topic. Publishes retained online
    status after connect and subscribes to its commands topic.
    """

    def __init__(
        self,
        device_id: str,
        token: str,
        host: str = "127.0.0.1",
        port: int = 1883,
        keepalive: int = 30,
        firmware_version: str | None = None,
        on_command: CommandHandler | None = None,
        on_connected: Callable[[], None] | None = None,
        on_disconnected: Callable[[], None] | None = None,
    ) -> None:
        if mqtt is None:
            raise RuntimeError("paho-mqtt is required for MqttDevice; install paho-mqtt>=2.0")
        self.device_id = device_id
        self.host = host
        self.port = port
        self.keepalive = keepalive
        self.firmware_version = firmware_version
        self.on_command = on_command
        self.on_connected = on_connected
        self.on_disconnected = on_disconnected
        self._connected = threading.Event()

        self._client = mqtt.Client(
            callback_api_version=mqtt.CallbackAPIVersion.VERSION2,
            client_id=device_id,
            protocol=mqtt.MQTTv311,
            clean_session=True,
        )
        self._client.username_pw_set(device_id, token)
        will_payload = json.dumps(
            {
                "device_id": device_id,
                "status": "offline",
                "timestamp": utc_now_rfc3339(),
            }
        )
        self._client.will_set(self.topic("status"), payload=will_payload, qos=1, retain=True)
        self._client.on_connect = self._on_connect
        self._client.on_disconnect = self._on_disconnect
        self._client.on_message = self._on_message

    def topic(self, kind: str) -> str:
        return f"eai/devices/{self.device_id}/{kind}"

    @property
    def is_connected(self) -> bool:
        return self._connected.is_set()

    def connect(self) -> None:
        self._client.connect(self.host, self.port, self.keepalive)
        self._client.loop_start()

    def wait_connected(self, timeout: float = 10.0) -> bool:
        return self._connected.wait(timeout)

    def publish_status(self, status: str, firmware_version: str | None = None) -> Any:
        payload: dict[str, Any] = {
            "device_id": self.device_id,
            "status": status,
            "timestamp": utc_now_rfc3339(),
        }
        version = firmware_version if firmware_version is not None else self.firmware_version
        if version:
            payload["firmware_version"] = version
        return self._client.publish(
            self.topic("status"), json.dumps(payload), qos=1, retain=True
        )

    def publish_telemetry(
        self,
        measurements: Mapping[str, float],
        timestamp: str | None = None,
    ) -> Any:
        payload = {
            "device_id": self.device_id,
            "timestamp": timestamp or utc_now_rfc3339(),
            "measurements": {name: float(value) for name, value in measurements.items()},
        }
        return self._client.publish(
            self.topic("telemetry"), json.dumps(payload), qos=1, retain=False
        )

    def publish_edge_inference(
        self,
        measurement_name: str,
        input_value: float,
        score: float,
        is_anomaly: bool,
        timestamp: str | None = None,
    ) -> Any:
        payload = {
            "device_id": self.device_id,
            "measurement_name": measurement_name,
            "input_value": float(input_value),
            "score": float(score),
            "is_anomaly": bool(is_anomaly),
            "inference_location": "edge",
            "timestamp": timestamp or utc_now_rfc3339(),
        }
        return self._client.publish(
            self.topic("inference"), json.dumps(payload), qos=1, retain=False
        )

    def disconnect(self, graceful: bool = True) -> None:
        if graceful:
            try:
                info = self.publish_status("offline")
                info.wait_for_publish(timeout=2.0)
            except Exception:  # noqa: BLE001 - disconnect must still complete
                logger.debug("offline status publish failed during disconnect", exc_info=True)
        try:
            self._client.disconnect()
        finally:
            self._client.loop_stop()
            self._connected.clear()

    def _on_connect(
        self,
        client: mqtt.Client,
        userdata: Any,
        flags: Any,
        reason_code: Any,
        properties: Any = None,
    ) -> None:
        del userdata, flags, properties
        failed = getattr(reason_code, "is_failure", True)
        if failed:
            logger.error("MQTT connection rejected: %s", reason_code)
            return
        client.subscribe(self.topic("commands"), qos=1)
        self.publish_status("online")
        self._connected.set()
        if self.on_connected is not None:
            self.on_connected()

    def _on_disconnect(
        self,
        client: mqtt.Client,
        userdata: Any,
        disconnect_flags: Any,
        reason_code: Any,
        properties: Any = None,
    ) -> None:
        del client, userdata, disconnect_flags, properties
        self._connected.clear()
        logger.info("MQTT disconnected (%s)", reason_code)
        if self.on_disconnected is not None:
            self.on_disconnected()

    def _on_message(self, client: mqtt.Client, userdata: Any, message: mqtt.MQTTMessage) -> None:
        del client, userdata
        if message.topic != self.topic("commands"):
            return
        try:
            payload = json.loads(message.payload.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError):
            logger.warning("Ignoring malformed command payload")
            return
        if not isinstance(payload, dict):
            return
        name = payload.get("name")
        params = payload.get("params")
        if not isinstance(name, str) or not isinstance(params, dict):
            logger.warning("Ignoring command with invalid name or params")
            return
        if self.on_command is None:
            return
        try:
            self.on_command(name, params)
        except Exception:  # noqa: BLE001 - device must stay connected
            logger.exception("Command handler failed for %s", name)
