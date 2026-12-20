"""REST helpers for device registration and read-only lookups."""

from __future__ import annotations

import json
import urllib.error
import urllib.request
from dataclasses import dataclass
from typing import Any


class ApiError(Exception):
    """Error returned by the toolkit REST API or a network failure."""

    def __init__(
        self,
        status: int,
        code: str,
        message: str,
        details: list[dict[str, str]] | None = None,
    ) -> None:
        super().__init__(f"HTTP {status} ({code}): {message}")
        self.status = status
        self.code = code
        self.message = message
        self.details = details or []


class DeviceAlreadyExistsError(ApiError):
    """Raised when a device ID is already registered (HTTP 409)."""


@dataclass
class RegistrationResult:
    device: dict[str, Any]
    credential: str


def _request(
    method: str,
    url: str,
    payload: dict[str, Any] | None = None,
    timeout: float = 10.0,
) -> tuple[int, Any]:
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers = {"Accept": "application/json"}
    if data is not None:
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            raw = response.read()
            return response.status, json.loads(raw) if raw else None
    except urllib.error.HTTPError as error:
        raw = error.read()
        try:
            body = json.loads(raw) if raw else {}
        except ValueError:
            body = {}
        detail = body.get("error", {}) if isinstance(body, dict) else {}
        code = detail.get("code", "http_error") if isinstance(detail, dict) else "http_error"
        message = (
            detail.get("message", f"HTTP {error.code}")
            if isinstance(detail, dict)
            else f"HTTP {error.code}"
        )
        details = detail.get("details") if isinstance(detail, dict) else None
        error_cls = DeviceAlreadyExistsError if error.code == 409 else ApiError
        raise error_cls(error.code, code, message, details) from None
    except urllib.error.URLError as error:
        raise ApiError(0, "network_error", f"Cannot reach backend: {error.reason}") from None


def register_device(
    api_url: str,
    device_id: str,
    name: str,
    device_type: str,
    platform: str,
    firmware_version: str | None = None,
    timeout: float = 10.0,
) -> RegistrationResult:
    """Register a device. The returned credential is shown only once."""
    payload = {
        "device_id": device_id,
        "name": name,
        "device_type": device_type,
        "platform": platform,
        "firmware_version": firmware_version,
    }
    _, body = _request("POST", f"{api_url.rstrip('/')}/api/v1/devices", payload, timeout)
    return RegistrationResult(device=body["device"], credential=body["credential"])


def get_device(api_url: str, device_id: str, timeout: float = 10.0) -> dict[str, Any]:
    _, body = _request("GET", f"{api_url.rstrip('/')}/api/v1/devices/{device_id}", timeout=timeout)
    return body


def delete_device(api_url: str, device_id: str, timeout: float = 10.0) -> None:
    _request("DELETE", f"{api_url.rstrip('/')}/api/v1/devices/{device_id}", timeout=timeout)


def get_settings(api_url: str, timeout: float = 10.0) -> dict[str, Any]:
    _, body = _request("GET", f"{api_url.rstrip('/')}/api/v1/settings", timeout=timeout)
    return body
