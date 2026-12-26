//! Performance helpers for modest PCs:
//! - Recommended quality (`1080p`/`720p` at `60`/`30` fps) based on hardware encoder and upload.
//! - Upload sufficiency check (sum of targets + 20% headroom, per YouTube guidelines).
//! - Adaptive bitrate state machine (steps down on congestion, recovers when stable).
//! - Software encoder detection and GPU-overload check.

use std::time::{Duration, Instant};

use crate::config::Resolution;

/// Minimum recommended headroom on upload bandwidth (20%, per YouTube guidelines).
pub const UPLOAD_HEADROOM: f64 = 1.20;
/// Minimum bitrate floor for adaptive stepping (kbps).
pub const ADAPTIVE_MIN_KBPS: u32 = 1000;
/// Wait before stepping bitrate back up after stable delivery.
pub const ADAPTIVE_RECOVER_AFTER: Duration = Duration::from_secs(20);
/// Minimum cooldown between consecutive bitrate step-downs.
pub const ADAPTIVE_DROP_COOLDOWN: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QualityRecommendation {
    pub resolution: Resolution,
    pub fps: u32,
    pub bitrate_kbps: u32,
}

/// Recommends a starting resolution, FPS and stream bitrate for this PC and connection.
pub fn recommend_quality(
    has_hw_encoder: bool,
    upload_kbps: Option<u32>,
    target_count: usize,
) -> QualityRecommendation {
    let targets = target_count.max(1) as f64;
    let available_per_target = upload_kbps.map(|up| ((up as f64) / (targets * UPLOAD_HEADROOM)) as u32);
    let can_do = |kbps: u32| available_per_target.is_none_or(|avail| avail >= kbps);

    if has_hw_encoder && can_do(6000) {
        QualityRecommendation { resolution: Resolution::P1080, fps: 60, bitrate_kbps: 6000 }
    } else if has_hw_encoder && can_do(4500) {
        QualityRecommendation { resolution: Resolution::P1080, fps: 30, bitrate_kbps: 4500 }
    } else if has_hw_encoder && can_do(3500) {
        QualityRecommendation { resolution: Resolution::P720, fps: 60, bitrate_kbps: 3500 }
    } else {
        let bitrate_kbps = available_per_target.map_or(2500, |avail| avail.clamp(ADAPTIVE_MIN_KBPS, 3000));
        QualityRecommendation { resolution: Resolution::P720, fps: 30, bitrate_kbps }
    }
}

/// Required upload bandwidth (kbps) for `target_count` simultaneous streams at `bitrate_kbps`,
/// including 20% headroom.
pub fn required_upload_kbps(bitrate_kbps: u32, target_count: usize) -> u32 {
    let total = bitrate_kbps as f64 * target_count.max(1) as f64 * UPLOAD_HEADROOM;
    total.ceil() as u32
}

/// Result of checking measured upload bandwidth against configured stream targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UploadCheck {
    pub required_kbps: u32,
    pub measured_kbps: u32,
    pub enough: bool,
}

pub fn check_upload_sufficient(measured_kbps: u32, bitrate_kbps: u32, target_count: usize) -> UploadCheck {
    let required_kbps = required_upload_kbps(bitrate_kbps, target_count);
    UploadCheck { required_kbps, measured_kbps, enough: measured_kbps >= required_kbps }
}

/// Whether the active encoder name indicates CPU/software encoding rather than a GPU encoder.
pub fn is_software_encoder(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("software")
        || lower.contains("microsoft h264")
        || lower.contains("x264")
        || lower.contains("cpu")
        || lower.contains("procesador")
}

/// Simple adaptive bitrate controller: drops in steps on congestion and recovers gradually when
/// delivery is stable again. If the driver ignores dynamic changes, callers fall back to warning.
#[derive(Clone, Debug)]
pub struct AdaptiveBitrate {
    target_kbps: u32,
    current_kbps: u32,
    floor_kbps: u32,
    last_drop: Option<Instant>,
    stable_since: Option<Instant>,
}

impl AdaptiveBitrate {
    pub fn new(target_kbps: u32) -> Self {
        let floor_kbps = ((target_kbps as f64) * 0.45).round() as u32;
        let floor_kbps = if target_kbps <= ADAPTIVE_MIN_KBPS {
            floor_kbps.max(250).min(target_kbps)
        } else {
            floor_kbps.max(ADAPTIVE_MIN_KBPS).min(target_kbps)
        };
        Self { target_kbps, current_kbps: target_kbps, floor_kbps, last_drop: None, stable_since: None }
    }

    #[allow(dead_code)]
    pub fn current_kbps(&self) -> u32 {
        self.current_kbps
    }

    #[allow(dead_code)]
    pub fn is_reduced(&self) -> bool {
        self.current_kbps < self.target_kbps
    }

    /// Reports a frame-drop/congestion tick. Returns `Some(new_kbps)` when the bitrate steps down.
    pub fn on_congestion(&mut self, now: Instant) -> Option<u32> {
        self.stable_since = None;
        if let Some(last) = self.last_drop
            && now.duration_since(last) < ADAPTIVE_DROP_COOLDOWN
        {
            return None;
        }
        let next = ((self.current_kbps as f64) * 0.80).round() as u32;
        let next = next.max(self.floor_kbps);
        if next < self.current_kbps {
            self.current_kbps = next;
            self.last_drop = Some(now);
            Some(next)
        } else {
            None
        }
    }

    /// Reports a stable delivery tick. Returns `Some(new_kbps)` when stepping back up.
    pub fn on_stable(&mut self, now: Instant) -> Option<u32> {
        if self.current_kbps >= self.target_kbps {
            self.stable_since = None;
            return None;
        }
        let since = *self.stable_since.get_or_insert(now);
        if now.duration_since(since) < ADAPTIVE_RECOVER_AFTER {
            return None;
        }
        let step = ((self.target_kbps - self.floor_kbps) / 4).max(250);
        let next = (self.current_kbps + step).min(self.target_kbps);
        self.current_kbps = next;
        self.stable_since = Some(now);
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommends_quality_for_hardware_and_modest_pcs() {
        let high = recommend_quality(true, Some(10_000), 1);
        assert_eq!((high.resolution, high.fps), (Resolution::P1080, 60));

        let modest = recommend_quality(false, Some(4_000), 1);
        assert_eq!((modest.resolution, modest.fps), (Resolution::P720, 30));

        let dual = recommend_quality(true, Some(10_000), 2);
        assert!(dual.bitrate_kbps <= 4500, "two targets share upload with 20% headroom");
    }

    #[test]
    fn upload_check_adds_twenty_percent_headroom() {
        assert_eq!(required_upload_kbps(4500, 1), 5400);
        assert_eq!(required_upload_kbps(4500, 2), 10800);
        assert!(check_upload_sufficient(11_000, 4500, 2).enough);
        assert!(!check_upload_sufficient(10_000, 4500, 2).enough);
    }

    #[test]
    fn adaptive_bitrate_drops_on_congestion_and_recovers_when_stable() {
        let t0 = Instant::now();
        let mut ab = AdaptiveBitrate::new(6000);
        assert_eq!(ab.current_kbps(), 6000);
        assert!(!ab.is_reduced());

        let dropped = ab.on_congestion(t0).expect("steps down");
        assert!(dropped < 6000 && ab.is_reduced());
        // Cooldown prevents instant cascading drops.
        assert_eq!(ab.on_congestion(t0 + Duration::from_secs(1)), None);

        // Recovers after stable interval.
        assert_eq!(ab.on_stable(t0 + Duration::from_secs(5)), None);
        let recovered = ab.on_stable(t0 + Duration::from_secs(26)).expect("steps up");
        assert!(recovered > dropped);
    }

    #[test]
    fn adaptive_bitrate_also_steps_down_below_1000_kbps() {
        let t0 = Instant::now();
        let mut ab = AdaptiveBitrate::new(800);
        let dropped = ab.on_congestion(t0).expect("steps down even below 1000 kbps");
        assert!((250..800).contains(&dropped));
    }

    #[test]
    fn detects_software_encoders() {
        assert!(is_software_encoder("Software"));
        assert!(is_software_encoder("Microsoft H264 Encoder MFT"));
        assert!(is_software_encoder("Procesador (Software)"));
        assert!(!is_software_encoder("NVIDIA H.264 Encoder MFT"));
        assert!(!is_software_encoder("AMDh264Encoder"));
    }
}
