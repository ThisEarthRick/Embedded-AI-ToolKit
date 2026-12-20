use std::collections::{HashMap, VecDeque};

/// Per `(device_id, measurement_name)` rolling Z-score detector. Mirrors the
/// algorithm in the simulator and the ESP32 example.
#[derive(Debug, Clone)]
pub struct DetectorState {
    pub threshold: f64,
    pub warmup_samples: usize,
    pub window_size: usize,
    windows: HashMap<(String, String), VecDeque<f64>>,
}

impl DetectorState {
    pub fn new(threshold: f64, warmup_samples: usize, window_size: usize) -> Self {
        Self {
            threshold,
            warmup_samples,
            window_size: window_size.max(1),
            windows: HashMap::new(),
        }
    }

    pub fn update_settings(
        &mut self,
        threshold: f64,
        warmup_samples: usize,
        window_size: usize,
    ) {
        self.threshold = threshold;
        self.warmup_samples = warmup_samples;
        self.window_size = window_size.max(1);
        for window in self.windows.values_mut() {
            while window.len() > self.window_size {
                window.pop_front();
            }
        }
    }

    fn score_for(window: &VecDeque<f64>, warmup: usize, threshold: f64, x: f64) -> (f64, bool) {
        if window.len() < warmup {
            return (0.0, false);
        }
        let n = window.len() as f64;
        let mean = window.iter().sum::<f64>() / n;
        let variance = window
            .iter()
            .map(|value| {
                let diff = value - mean;
                diff * diff
            })
            .sum::<f64>()
            / n;
        let std_dev = variance.sqrt();
        if !std_dev.is_finite() || std_dev <= 1e-12 {
            return (0.0, false);
        }
        let score = (x - mean) / std_dev;
        if !score.is_finite() {
            return (0.0, false);
        }
        (score, score.abs() > threshold)
    }

    /// Scores a sample against previous samples, then records it in the window.
    pub fn evaluate_and_record(
        &mut self,
        device_id: &str,
        measurement_name: &str,
        x: f64,
    ) -> (f64, bool) {
        let key = (device_id.to_string(), measurement_name.to_string());
        let warmup = self.warmup_samples;
        let threshold = self.threshold;
        let window_size = self.window_size;
        let window = self.windows.entry(key).or_default();
        let result = Self::score_for(window, warmup, threshold, x);
        window.push_back(x);
        while window.len() > window_size {
            window.pop_front();
        }
        result
    }

    /// Scores a sample against the current window without recording it.
    /// Unknown keys are in warm-up and return `(0.0, false)`.
    pub fn evaluate_only(&self, device_id: &str, measurement_name: &str, x: f64) -> (f64, bool) {
        let key = (device_id.to_string(), measurement_name.to_string());
        match self.windows.get(&key) {
            Some(window) => Self::score_for(window, self.warmup_samples, self.threshold, x),
            None => (0.0, false),
        }
    }

    pub fn drop_device(&mut self, device_id: &str) {
        self.windows.retain(|(id, _), _| id != device_id);
    }

    #[cfg(test)]
    pub fn window_len(&self, device_id: &str, measurement_name: &str) -> usize {
        self.windows
            .get(&(device_id.to_string(), measurement_name.to_string()))
            .map(VecDeque::len)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warms_up_before_scoring() {
        let mut detector = DetectorState::new(3.0, 3, 10);
        assert_eq!(detector.evaluate_and_record("d", "t", 10.0), (0.0, false));
        assert_eq!(detector.evaluate_and_record("d", "t", 10.1), (0.0, false));
        assert_eq!(detector.evaluate_and_record("d", "t", 9.9), (0.0, false));
        let (score, is_anomaly) = detector.evaluate_and_record("d", "t", 10.0);
        assert_eq!(score, 0.0);
        assert!(!is_anomaly);
    }

    #[test]
    fn detects_high_and_low_anomalies_with_signed_score() {
        let mut detector = DetectorState::new(3.0, 5, 100);
        for value in [10.0, 10.1, 9.9, 10.0, 10.05] {
            detector.evaluate_and_record("d", "temperature", value);
        }
        let (high_score, high_flag) = detector.evaluate_and_record("d", "temperature", 20.0);
        assert!(high_score > 3.0);
        assert!(high_flag);

        let mut low_detector = DetectorState::new(3.0, 5, 100);
        for value in [10.0, 10.1, 9.9, 10.0, 10.05] {
            low_detector.evaluate_and_record("d", "temperature", value);
        }
        let (low_score, low_flag) = low_detector.evaluate_and_record("d", "temperature", 0.0);
        assert!(low_score < -3.0);
        assert!(low_flag);
    }

    #[test]
    fn zero_variance_is_never_anomalous() {
        let mut detector = DetectorState::new(3.0, 3, 100);
        for _ in 0..5 {
            detector.evaluate_and_record("d", "t", 10.0);
        }
        assert_eq!(detector.evaluate_and_record("d", "t", 50.0), (0.0, false));
    }

    #[test]
    fn threshold_is_strict() {
        // Population std of [0, 2] is 1.0, mean is 1.0: scoring x = 4 gives z = 3.0.
        let mut detector = DetectorState::new(3.0, 2, 10);
        detector.evaluate_and_record("d", "t", 0.0);
        detector.evaluate_and_record("d", "t", 2.0);
        let (score, is_anomaly) = detector.evaluate_and_record("d", "t", 4.0);
        assert!((score - 3.0).abs() < 1e-12);
        assert!(!is_anomaly);
    }

    #[test]
    fn evaluate_only_does_not_append() {
        let mut detector = DetectorState::new(3.0, 2, 10);
        assert_eq!(detector.evaluate_only("d", "t", 5.0), (0.0, false));
        assert_eq!(detector.window_len("d", "t"), 0);
        detector.evaluate_and_record("d", "t", 0.0);
        detector.evaluate_and_record("d", "t", 2.0);
        let (score, is_anomaly) = detector.evaluate_only("d", "t", 10.0);
        assert!(score > 3.0);
        assert!(is_anomaly);
        assert_eq!(detector.window_len("d", "t"), 2);
    }

    #[test]
    fn window_is_trimmed_and_settings_shrink_trims() {
        let mut detector = DetectorState::new(3.0, 1, 3);
        for value in [1.0, 2.0, 3.0, 4.0, 5.0] {
            detector.evaluate_and_record("d", "t", value);
        }
        assert_eq!(detector.window_len("d", "t"), 3);
        detector.update_settings(3.0, 1, 2);
        assert_eq!(detector.window_len("d", "t"), 2);
    }

    #[test]
    fn drop_device_removes_only_that_device() {
        let mut detector = DetectorState::new(3.0, 1, 10);
        detector.evaluate_and_record("a", "t", 1.0);
        detector.evaluate_and_record("b", "t", 1.0);
        detector.drop_device("a");
        assert_eq!(detector.window_len("a", "t"), 0);
        assert_eq!(detector.window_len("b", "t"), 1);
    }
}
