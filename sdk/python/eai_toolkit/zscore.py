"""Z-score anomaly detector.

This mirrors backend/src/inference/zscore.rs exactly:
- scores a sample against previous samples only, then appends it;
- warm-up until the window holds `warmup_samples` previous values;
- population standard deviation (divide by n);
- zero variance (std <= 1e-12) returns (0.0, False) without NaN/Infinity;
- anomaly when abs(score) > threshold.
"""

from __future__ import annotations

import math
from collections import deque
from datetime import datetime, timezone

ZERO_STDDEV_EPSILON = 1e-12


def utc_now_rfc3339() -> str:
    """Current UTC time formatted as RFC 3339 with milliseconds (Z suffix)."""
    now = datetime.now(timezone.utc)
    return now.strftime("%Y-%m-%dT%H:%M:%S.") + f"{now.microsecond // 1000:03d}Z"


class ZScoreDetector:
    def __init__(
        self,
        threshold: float = 3.0,
        warmup_samples: int = 20,
        window_size: int = 100,
    ) -> None:
        if not math.isfinite(threshold) or threshold <= 0:
            raise ValueError("threshold must be a finite number > 0")
        if warmup_samples < 1:
            raise ValueError("warmup_samples must be >= 1")
        if window_size < warmup_samples:
            raise ValueError("window_size must be >= warmup_samples")
        self.threshold = float(threshold)
        self.warmup_samples = int(warmup_samples)
        self.window_size = int(window_size)
        self._window: deque[float] = deque(maxlen=self.window_size)

    @property
    def sample_count(self) -> int:
        return len(self._window)

    def evaluate(self, value: float) -> tuple[float, bool]:
        """Score a value against the current window without recording it."""
        if not math.isfinite(value):
            raise ValueError("value must be a finite number")
        if len(self._window) < self.warmup_samples:
            return 0.0, False
        n = len(self._window)
        mean = sum(self._window) / n
        variance = sum((sample - mean) ** 2 for sample in self._window) / n
        std_dev = math.sqrt(variance)
        if not math.isfinite(std_dev) or std_dev <= ZERO_STDDEV_EPSILON:
            return 0.0, False
        score = (value - mean) / std_dev
        if not math.isfinite(score):
            return 0.0, False
        return score, abs(score) > self.threshold

    def update(self, value: float) -> tuple[float, bool]:
        """Score a value against previous samples, then record it."""
        score, is_anomaly = self.evaluate(value)
        self._window.append(value)
        return score, is_anomaly

    def reset(self) -> None:
        self._window.clear()

    def update_settings(
        self,
        threshold: float,
        warmup_samples: int,
        window_size: int,
    ) -> None:
        if not math.isfinite(threshold) or threshold <= 0:
            raise ValueError("threshold must be a finite number > 0")
        if warmup_samples < 1 or window_size < warmup_samples:
            raise ValueError("invalid warmup_samples/window_size")
        self.threshold = float(threshold)
        self.warmup_samples = int(warmup_samples)
        self.window_size = int(window_size)
        trimmed: deque[float] = deque(list(self._window)[-window_size:], maxlen=window_size)
        self._window = trimmed
