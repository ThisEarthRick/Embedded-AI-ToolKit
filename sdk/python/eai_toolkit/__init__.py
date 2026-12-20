"""Python device SDK for the Embedded AI Toolkit.

The message formats follow docs/MQTT_PROTOCOL.md and the Z-score algorithm
mirrors docs/ARCHITECTURE.md section 4.2.
"""

from .client import MqttDevice
from .registration import (
    ApiError,
    DeviceAlreadyExistsError,
    RegistrationResult,
    delete_device,
    get_device,
    get_settings,
    register_device,
)
from .zscore import ZScoreDetector, utc_now_rfc3339

__all__ = [
    "ApiError",
    "DeviceAlreadyExistsError",
    "MqttDevice",
    "RegistrationResult",
    "ZScoreDetector",
    "delete_device",
    "get_device",
    "get_settings",
    "register_device",
    "utc_now_rfc3339",
]
