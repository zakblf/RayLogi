//! A device's live settings: read them all, or change one.
//!
//! Every command opens one channel straight to the device over its route and
//! runs all its reads and writes on it; there is no enumeration pass, so a
//! change costs one channel open plus a handful of HID++ round trips. Writes to mice land in volatile memory (the device
//! forgets them when it powers off); keyboard backlight and Fn lock persist.

use openlogi_core::config::{SMARTSHIFT_AUTO_DISENGAGE_DEFAULT, SmartShift};
use openlogi_core::hid::{
    BacklightChange, BacklightControls, BacklightMode, BacklightState, DeviceRoute, Dpi, DpiInfo,
    ScrollWheelMode, SmartShiftAutoDisengage, SmartShiftMode, SmartShiftStatus,
    SmartShiftThreshold, WriteError,
};
use serde::Serialize;
use tracing::warn;

/// `raylogi settings`: every setting the device offers, with its value now.
///
/// A field is `None` when the device lacks the feature. A feature that exists
/// but failed to answer is named in [`Self::unreadable`] instead, so a flaky
/// read never looks like a missing feature.
#[derive(Debug, Default, Serialize)]
pub struct SettingsReport {
    dpi: Option<DpiSetting>,
    wheel: Option<WheelSetting>,
    scroll: Option<ScrollSetting>,
    fn_lock: Option<bool>,
    backlight: Option<BacklightSetting>,
    unreadable: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
struct DpiSetting {
    current: u16,
    /// Every value the sensor accepts, ascending.
    values: Vec<u16>,
}

impl From<DpiInfo> for DpiSetting {
    fn from(info: DpiInfo) -> Self {
        Self {
            current: info.current.into_inner(),
            values: info
                .capabilities
                .values()
                .iter()
                .map(|dpi| dpi.into_inner())
                .collect(),
        }
    }
}

/// The SmartShift wheel: ratchet or free-spin, and when a fast flick frees it.
#[derive(Debug, Serialize)]
pub struct WheelSetting {
    /// `"ratchet"` or `"free"`.
    mode: &'static str,
    /// Whether a fast flick releases the ratchet into free-spin.
    smartshift: bool,
    /// Speed that releases the ratchet, in quarter turns per second; `None`
    /// while SmartShift is off.
    threshold: Option<u8>,
}

impl From<SmartShiftStatus> for WheelSetting {
    fn from(status: SmartShiftStatus) -> Self {
        let threshold = status
            .auto_disengage
            .threshold()
            .map(SmartShiftThreshold::into_inner);
        Self {
            mode: match status.mode {
                SmartShiftMode::Ratchet => "ratchet",
                SmartShiftMode::Free => "free",
            },
            smartshift: threshold.is_some(),
            threshold,
        }
    }
}

#[derive(Debug, Serialize)]
struct ScrollSetting {
    /// Whether the wheel direction is flipped in the device itself.
    inverted: bool,
}

impl From<ScrollWheelMode> for ScrollSetting {
    fn from(mode: ScrollWheelMode) -> Self {
        Self {
            inverted: mode.inverted,
        }
    }
}

/// A keyboard backlight, as the extension shows and changes it.
#[derive(Debug, Serialize)]
pub struct BacklightSetting {
    enabled: bool,
    /// Whether the ambient-light sensor picks the level.
    automatic: bool,
    level: u8,
    levels: u8,
    /// What else software may change beyond on/off: `"automatic"` (switch
    /// the ambient-light sensor) and `"level"` (pick a brightness).
    controls: Vec<&'static str>,
}

impl From<BacklightState> for BacklightSetting {
    fn from(state: BacklightState) -> Self {
        Self {
            enabled: state.enabled,
            automatic: state.mode == BacklightMode::Automatic,
            level: state.current_level,
            levels: state.nb_levels,
            controls: [
                (BacklightControls::AUTOMATIC, "automatic"),
                (BacklightControls::LEVEL, "level"),
            ]
            .into_iter()
            .filter(|(control, _)| state.controls.contains(*control))
            .map(|(_, name)| name)
            .collect(),
        }
    }
}

/// Read every setting `route` offers.
///
/// Fails only when the device itself is unreachable; a missing feature is a
/// `None` field.
pub async fn read(route: &DeviceRoute) -> Result<SettingsReport, WriteError> {
    let shared = openlogi_hid::host::open_shared(route).await?;
    let mut report = SettingsReport::default();
    // One channel for every read, one feature at a time: HID++ answers one
    // request per device at a time anyway.
    report.dpi = optional(
        "dpi",
        openlogi_hid::get_dpi_info_on(&shared).await,
        &mut report,
    )?
    .map(DpiSetting::from);
    report.wheel = optional(
        "wheel",
        openlogi_hid::get_smartshift_status_on(&shared).await,
        &mut report,
    )?
    .map(WheelSetting::from);
    report.scroll = optional(
        "scroll",
        openlogi_hid::get_scroll_wheel_mode_on(&shared).await,
        &mut report,
    )?
    .map(ScrollSetting::from);
    report.fn_lock = optional(
        "fn_lock",
        openlogi_hid::get_fn_lock_on(&shared).await,
        &mut report,
    )?
    .map(|state| state.fn_lock);
    report.backlight = optional(
        "backlight",
        openlogi_hid::get_backlight_on(&shared).await,
        &mut report,
    )?
    .map(BacklightSetting::from);
    Ok(report)
}

/// Sort one read into present, absent (the feature is missing) or unreadable.
/// An unreachable device fails the whole read: nothing else would answer.
fn optional<T>(
    name: &'static str,
    result: Result<T, WriteError>,
    report: &mut SettingsReport,
) -> Result<Option<T>, WriteError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(WriteError::FeatureUnsupported { .. }) => Ok(None),
        Err(error @ (WriteError::DeviceNotFound | WriteError::DeviceUnreachable { .. })) => {
            Err(error)
        }
        Err(error) => {
            warn!(setting = name, %error, "setting could not be read");
            report.unreadable.push(name);
            Ok(None)
        }
    }
}

/// Set the sensor DPI to the supported value nearest `requested`, and return
/// the DPI now in effect.
pub async fn set_dpi(route: &DeviceRoute, requested: u16) -> Result<u16, WriteError> {
    let shared = openlogi_hid::host::open_shared(route).await?;
    let info = openlogi_hid::get_dpi_info_on(&shared).await?;
    let dpi = info.capabilities.nearest(Dpi::new(requested));
    openlogi_hid::set_dpi_on(&shared, dpi).await?;
    Ok(dpi.into_inner())
}

/// What `raylogi wheel` changes; unset fields keep their current value.
#[derive(Debug, Clone, Copy, Default)]
pub struct WheelChange {
    mode: Option<SmartShiftMode>,
    smartshift: Option<bool>,
    threshold: Option<SmartShiftThreshold>,
}

/// A release threshold SmartShift would not accept.
#[derive(Debug, thiserror::Error)]
#[error("threshold {0} is outside the accepted range")]
pub struct InvalidThreshold(u8);

impl WheelChange {
    /// A change, refused before any I/O when `threshold` is out of range.
    pub fn new(
        mode: Option<SmartShiftMode>,
        smartshift: Option<bool>,
        threshold: Option<u8>,
    ) -> Result<Self, InvalidThreshold> {
        let threshold = threshold
            .map(|raw| {
                SmartShiftThreshold::try_new(raw)
                    .ok()
                    .filter(|threshold| {
                        SmartShift::accepts_auto_disengage(SmartShiftAutoDisengage::Threshold(
                            *threshold,
                        ))
                    })
                    .ok_or(InvalidThreshold(raw))
            })
            .transpose()?;
        Ok(Self {
            mode,
            smartshift,
            threshold,
        })
    }

    /// `status` with this change applied.
    pub fn apply(self, mut status: SmartShiftStatus) -> SmartShiftStatus {
        if let Some(mode) = self.mode {
            status.mode = mode;
        }
        if let Some(threshold) = self.threshold {
            status.auto_disengage = SmartShiftAutoDisengage::Threshold(threshold);
        }
        match self.smartshift {
            Some(false) => status.auto_disengage = SmartShiftAutoDisengage::Permanent,
            Some(true) if status.auto_disengage.is_permanent() => {
                status.auto_disengage =
                    SmartShiftAutoDisengage::Threshold(SMARTSHIFT_AUTO_DISENGAGE_DEFAULT);
            }
            Some(true) | None => {}
        }
        status
    }
}

/// Apply `change` to the SmartShift wheel and return its new state.
pub async fn set_wheel(
    route: &DeviceRoute,
    change: WheelChange,
) -> Result<WheelSetting, WriteError> {
    let shared = openlogi_hid::host::open_shared(route).await?;
    let status = change.apply(openlogi_hid::get_smartshift_status_on(&shared).await?);
    openlogi_hid::set_smartshift_on(&shared, status).await?;
    Ok(WheelSetting::from(status))
}

/// Flip or set the scroll direction; return whether it is now inverted.
pub async fn set_scroll_inversion(
    route: &DeviceRoute,
    inverted: Option<bool>,
) -> Result<bool, WriteError> {
    let shared = openlogi_hid::host::open_shared(route).await?;
    let inverted = match inverted {
        Some(inverted) => inverted,
        None => {
            !openlogi_hid::get_scroll_wheel_mode_on(&shared)
                .await?
                .inverted
        }
    };
    openlogi_hid::set_scroll_inversion_on(&shared, inverted).await?;
    Ok(inverted)
}

/// Flip or set Fn lock; return whether it is now on.
pub async fn set_fn_lock(route: &DeviceRoute, on: Option<bool>) -> Result<bool, WriteError> {
    let shared = openlogi_hid::host::open_shared(route).await?;
    let on = match on {
        Some(on) => on,
        None => !openlogi_hid::get_fn_lock_on(&shared).await?.fn_lock,
    };
    Ok(openlogi_hid::set_fn_lock_on(&shared, on).await?.fn_lock)
}

/// What `raylogi backlight` changes.
#[derive(Debug, Clone, Copy)]
pub enum BacklightRequest {
    /// Turn it on when off, off when on.
    Toggle,
    /// One explicit change.
    Change(BacklightChange),
}

/// Apply `request` to the keyboard backlight and return its new state.
pub async fn set_backlight(
    route: &DeviceRoute,
    request: BacklightRequest,
) -> Result<BacklightSetting, WriteError> {
    let shared = openlogi_hid::host::open_shared(route).await?;
    match request {
        BacklightRequest::Toggle => openlogi_hid::toggle_backlight_on(&shared).await,
        BacklightRequest::Change(change) => {
            openlogi_hid::update_backlight_on(&shared, change).await
        }
    }
    .map(BacklightSetting::from)
}

/// `raylogi latency`: how long backlight reads take on a held channel and on
/// a freshly opened one, each after the same idle gap.
#[derive(Debug, Serialize)]
pub struct LatencyReport {
    held_ms: Vec<u128>,
    fresh_ms: Vec<u128>,
}

/// Alternate reads on one held channel with reads that open their own, so a
/// first-reply stall can be pinned on the link or on the open.
pub async fn latency(
    route: &DeviceRoute,
    rounds: u8,
    gap: std::time::Duration,
) -> Result<LatencyReport, WriteError> {
    let held = openlogi_hid::host::open_shared(route).await?;
    let mut report = LatencyReport {
        held_ms: Vec::new(),
        fresh_ms: Vec::new(),
    };
    for _ in 0..rounds {
        tokio::time::sleep(gap).await;
        let started = std::time::Instant::now();
        openlogi_hid::get_backlight_on(&held).await?;
        report.held_ms.push(started.elapsed().as_millis());

        tokio::time::sleep(gap).await;
        let started = std::time::Instant::now();
        let fresh = openlogi_hid::host::open_shared(route).await?;
        openlogi_hid::get_backlight_on(&fresh).await?;
        report.fresh_ms.push(started.elapsed().as_millis());
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use openlogi_core::config::SMARTSHIFT_AUTO_DISENGAGE_DEFAULT;
    use openlogi_core::hid::{
        SmartShiftAutoDisengage, SmartShiftMode, SmartShiftStatus, SmartShiftThreshold,
    };

    use super::{InvalidThreshold, WheelChange, WheelSetting};

    fn status(mode: SmartShiftMode, auto_disengage: SmartShiftAutoDisengage) -> SmartShiftStatus {
        SmartShiftStatus {
            mode,
            auto_disengage,
            tunable_torque: None,
        }
    }

    fn threshold(raw: u8) -> SmartShiftAutoDisengage {
        SmartShiftAutoDisengage::Threshold(
            SmartShiftThreshold::try_new(raw).expect("test threshold is in range"),
        )
    }

    #[test]
    fn an_empty_change_keeps_the_wheel_as_it_is() {
        let current = status(SmartShiftMode::Ratchet, threshold(20));
        assert_eq!(WheelChange::default().apply(current), current);
    }

    #[test]
    fn turning_smartshift_on_from_permanent_uses_the_default_threshold() {
        let current = status(SmartShiftMode::Ratchet, SmartShiftAutoDisengage::Permanent);
        let change = WheelChange::new(None, Some(true), None).expect("valid change");
        let applied = change.apply(current);
        assert_eq!(
            applied.auto_disengage,
            SmartShiftAutoDisengage::Threshold(SMARTSHIFT_AUTO_DISENGAGE_DEFAULT)
        );
    }

    #[test]
    fn turning_smartshift_off_keeps_the_ratchet_engaged() {
        let current = status(SmartShiftMode::Ratchet, threshold(20));
        let change = WheelChange::new(None, Some(false), None).expect("valid change");
        let applied = change.apply(current);
        assert!(applied.auto_disengage.is_permanent());
        let shown = serde_json::to_value(WheelSetting::from(applied)).expect("serializes");
        assert_eq!(
            shown,
            serde_json::json!({"mode": "ratchet", "smartshift": false, "threshold": null})
        );
    }

    #[test]
    fn out_of_range_thresholds_are_refused_before_any_io() {
        for raw in [0, 2, 255] {
            let error = WheelChange::new(None, None, Some(raw)).expect_err("out of range");
            assert!(matches!(error, InvalidThreshold(value) if value == raw));
        }
    }

    #[test]
    fn mode_and_threshold_change_together() {
        let current = status(SmartShiftMode::Ratchet, SmartShiftAutoDisengage::Permanent);
        let change =
            WheelChange::new(Some(SmartShiftMode::Free), None, Some(40)).expect("valid change");
        let applied = change.apply(current);
        assert_eq!(applied, status(SmartShiftMode::Free, threshold(40)));
    }
}
