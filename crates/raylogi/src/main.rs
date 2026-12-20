//! `raylogi`: the one-shot backend of the RayLogi Raycast extension.
//!
//! Every invocation enumerates the host's HID++ devices itself, does one job,
//! prints exactly one JSON envelope on stdout and exits. Nothing stays
//! resident and no OpenLogi agent is involved, so on macOS the Input
//! Monitoring grant that counts is the one held by whoever launched this
//! process (Raycast, when the extension runs it). Logs go to stderr.

use std::process::ExitCode;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};
use openlogi_core::hid::{BacklightChange, DeviceRoute, SmartShiftMode, WriteError};
use serde::Serialize;

mod address;
mod keep;
mod report;
mod settings;

use report::{DevicesReport, Envelope, PermissionReport};
use settings::{BacklightRequest, WheelChange};

/// RayLogi: drive Logitech HID++ devices from Raycast, one command at a time.
#[derive(Debug, Parser)]
#[command(
    name = "raylogi",
    version,
    about,
    long_about = None,
    after_help = "Logs go to stderr; set OPENLOGI_LOG (e.g. OPENLOGI_LOG=debug) to change the filter."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List connected Logitech HID++ devices with battery and capabilities.
    Devices,
    /// Report whether this process may open HID devices (macOS Input
    /// Monitoring), optionally asking macOS for it first.
    Permission {
        /// Raise the macOS consent prompt when the grant is still undecided.
        /// Without it, the status is only read and nothing prompts.
        #[arg(long)]
        request: bool,
    },
    /// Read every setting a device offers.
    Settings(DeviceArg),
    /// Set the sensor DPI (the nearest supported value is used).
    Dpi {
        #[command(flatten)]
        device: DeviceArg,
        /// Requested DPI.
        #[arg(long)]
        set: u16,
    },
    /// Change the SmartShift wheel; unset options keep their value.
    Wheel {
        #[command(flatten)]
        device: DeviceArg,
        /// Ratchet (clicky) or free-spin.
        #[arg(long, value_enum)]
        mode: Option<WheelMode>,
        /// Whether a fast flick releases the ratchet.
        #[arg(long, value_enum)]
        smartshift: Option<Switch>,
        /// Speed that releases the ratchet, in quarter turns per second.
        #[arg(long)]
        threshold: Option<u8>,
    },
    /// Set the scroll direction, or flip it when --inverted is omitted.
    Scroll {
        #[command(flatten)]
        device: DeviceArg,
        /// Natural (inverted) scrolling.
        #[arg(long, value_enum)]
        inverted: Option<Switch>,
    },
    /// Set Fn lock, or flip it when --set is omitted.
    FnLock {
        #[command(flatten)]
        device: DeviceArg,
        /// On: bare top-row keys send F1–F12.
        #[arg(long, value_enum)]
        set: Option<Switch>,
    },
    /// Change the keyboard backlight; exactly one change per run.
    Backlight(BacklightArgs),
    /// List the Bluetooth and wired devices connected now, with the OS node
    /// that carries each; a new node means the device reconnected. Talks to
    /// no device.
    Presence,
    /// Put remembered mouse settings back, all on one connection.
    Restore {
        #[command(flatten)]
        device: DeviceArg,
        /// DPI (the nearest supported value is used).
        #[arg(long)]
        dpi: Option<u16>,
        /// Ratchet (clicky) or free-spin.
        #[arg(long, value_enum)]
        mode: Option<WheelMode>,
        /// Whether a fast flick releases the ratchet.
        #[arg(long, value_enum)]
        smartshift: Option<Switch>,
        /// Speed that releases the ratchet, in quarter turns per second.
        #[arg(long)]
        threshold: Option<u8>,
        /// Natural (inverted) scrolling.
        #[arg(long, value_enum)]
        scroll_inverted: Option<Switch>,
    },
    /// Diagnostic: time backlight reads on one held channel against reads
    /// that each open a fresh one, to tell a slow link from a slow open.
    #[command(hide = true)]
    Latency {
        #[command(flatten)]
        device: DeviceArg,
        /// Rounds; each times one held and one fresh read.
        #[arg(long, default_value_t = 6)]
        rounds: u8,
        /// Idle time before every read, in milliseconds.
        #[arg(long, default_value_t = 1500)]
        gap_ms: u64,
    },
}

/// The device a command acts on.
#[derive(Debug, Args)]
struct DeviceArg {
    /// The `id` that `raylogi devices` reported, passed unchanged.
    #[arg(long = "device")]
    address: String,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = false, id = "change")]
struct BacklightArgs {
    #[command(flatten)]
    device: DeviceArg,
    /// Turn it on when off, off when on.
    #[arg(long, group = "change")]
    toggle: bool,
    /// Turn it on or off.
    #[arg(long, value_enum, group = "change")]
    set: Option<Switch>,
    /// Hold this brightness level (0 is the lowest).
    #[arg(long, group = "change")]
    level: Option<u8>,
    /// Let the ambient-light sensor pick the level.
    #[arg(long, value_enum, group = "change")]
    automatic: Option<Switch>,
}

impl BacklightArgs {
    fn request(&self) -> BacklightRequest {
        if let Some(on) = self.set {
            BacklightRequest::Change(BacklightChange::Enabled(on.is_on()))
        } else if let Some(level) = self.level {
            BacklightRequest::Change(BacklightChange::Level(level))
        } else if let Some(on) = self.automatic {
            BacklightRequest::Change(BacklightChange::Automatic(on.is_on()))
        } else {
            // clap's required group leaves `--toggle` as the only other way here.
            BacklightRequest::Toggle
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Switch {
    On,
    Off,
}

impl Switch {
    fn is_on(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum WheelMode {
    Ratchet,
    Free,
}

impl From<WheelMode> for SmartShiftMode {
    fn from(mode: WheelMode) -> Self {
        match mode {
            WheelMode::Ratchet => Self::Ratchet,
            WheelMode::Free => Self::Free,
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    openlogi_core::logging::init_stderr();
    let cli = Cli::parse();
    let (json, ok) = match cli.command {
        Command::Devices => render(&devices().await),
        Command::Permission { request } => render(&permission(request).await),
        Command::Settings(device) => {
            render(&on_device(&device, |route| async move { settings::read(&route).await }).await)
        }
        Command::Dpi { device, set } => render(
            &on_device(&device, |route| async move {
                settings::set_dpi(&route, set).await.map(|dpi| Dpi { dpi })
            })
            .await,
        ),
        Command::Wheel {
            device,
            mode,
            smartshift,
            threshold,
        } => {
            match WheelChange::new(
                mode.map(SmartShiftMode::from),
                smartshift.map(Switch::is_on),
                threshold,
            ) {
                Ok(change) => render(
                    &on_device(&device, |route| async move {
                        settings::set_wheel(&route, change).await
                    })
                    .await,
                ),
                Err(error) => render(&Envelope::<()>::error("invalid_value", error.to_string())),
            }
        }
        Command::Scroll { device, inverted } => render(
            &on_device(&device, |route| async move {
                settings::set_scroll_inversion(&route, inverted.map(Switch::is_on))
                    .await
                    .map(|inverted| Scroll { inverted })
            })
            .await,
        ),
        Command::FnLock { device, set } => render(
            &on_device(&device, |route| async move {
                settings::set_fn_lock(&route, set.map(Switch::is_on))
                    .await
                    .map(|fn_lock| FnLock { fn_lock })
            })
            .await,
        ),
        Command::Presence => render(&presence().await),
        Command::Restore {
            device,
            dpi,
            mode,
            smartshift,
            threshold,
            scroll_inverted,
        } => {
            let wheel = WheelArgs {
                mode,
                smartshift,
                threshold,
            };
            render(&restore(&device, dpi, wheel, scroll_inverted).await)
        }
        Command::Latency {
            device,
            rounds,
            gap_ms,
        } => render(
            &on_device(&device, |route| async move {
                settings::latency(&route, rounds, Duration::from_millis(gap_ms)).await
            })
            .await,
        ),
        Command::Backlight(args) => {
            let request = args.request();
            render(
                &on_device(&args.device, |route| async move {
                    settings::set_backlight(&route, request).await
                })
                .await,
            )
        }
    };
    println!("{json}");
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Serialize an envelope, keeping its success flag for the exit status.
fn render<T: serde::Serialize>(envelope: &Envelope<T>) -> (String, bool) {
    let ok = envelope.is_ok();
    match serde_json::to_string(envelope) {
        Ok(json) => (json, ok),
        Err(error) => {
            let fallback: Envelope<()> = Envelope::error("serialization_failed", error.to_string());
            // A unit-data error envelope holds only strings and integers.
            let json = serde_json::to_string(&fallback).unwrap_or_default();
            (json, false)
        }
    }
}

async fn devices() -> Envelope<DevicesReport> {
    if !openlogi_hid::permissions::has_access() {
        // Without the grant every open is denied and enumeration only spends
        // its repair retries (over a second) before finding nothing; answer
        // at once so the extension can show its permission screen instead.
        return Envelope::ok(DevicesReport::from_inventories(&[], false));
    }
    match openlogi_hid::enumerate().await {
        Ok(inventories) => Envelope::ok(DevicesReport::from_inventories(&inventories, true)),
        Err(error) => Envelope::error("enumeration_failed", error.to_string()),
    }
}

#[derive(Debug, Serialize)]
struct Dpi {
    dpi: u16,
}

#[derive(Debug, Serialize)]
struct Scroll {
    inverted: bool,
}

#[derive(Debug, Serialize)]
struct FnLock {
    fn_lock: bool,
}

/// Run one device operation, refusing an address `raylogi devices` did not
/// produce and turning a failure into a coded error envelope.
async fn on_device<T, F, Fut>(device: &DeviceArg, operation: F) -> Envelope<T>
where
    F: FnOnce(DeviceRoute) -> Fut,
    Fut: Future<Output = Result<T, WriteError>>,
{
    let Some(route) = address::decode(&device.address) else {
        return Envelope::error(
            "invalid_device",
            "not a device id from `raylogi devices`".to_string(),
        );
    };
    if !openlogi_hid::permissions::has_access() {
        return Envelope::error(
            "input_monitoring_denied",
            "macOS Input Monitoring is not granted to this process".to_string(),
        );
    }
    match operation(route).await {
        Ok(data) => Envelope::ok(data),
        Err(error) => Envelope::error(write_error_code(&error), error.to_string()),
    }
}

/// The stable code the extension matches on for a failed device operation.
fn write_error_code(error: &WriteError) -> &'static str {
    match error {
        WriteError::DeviceNotFound | WriteError::DeviceUnreachable { .. } => "device_unreachable",
        WriteError::FeatureUnsupported { .. } => "unsupported",
        _ => "write_failed",
    }
}

/// The wheel options `wheel` and `restore` share.
struct WheelArgs {
    mode: Option<WheelMode>,
    smartshift: Option<Switch>,
    threshold: Option<u8>,
}

impl WheelArgs {
    /// The change these options ask for; `None` when they ask for nothing.
    fn change(&self) -> Result<Option<WheelChange>, settings::InvalidThreshold> {
        if self.mode.is_none() && self.smartshift.is_none() && self.threshold.is_none() {
            return Ok(None);
        }
        WheelChange::new(
            self.mode.map(SmartShiftMode::from),
            self.smartshift.map(Switch::is_on),
            self.threshold,
        )
        .map(Some)
    }
}

async fn restore(
    device: &DeviceArg,
    dpi: Option<u16>,
    wheel: WheelArgs,
    scroll_inverted: Option<Switch>,
) -> Envelope<keep::Restored> {
    let wheel = match wheel.change() {
        Ok(wheel) => wheel,
        Err(error) => return Envelope::error("invalid_value", error.to_string()),
    };
    let restore = keep::Restore {
        dpi,
        wheel,
        scroll_inverted: scroll_inverted.map(Switch::is_on),
    };
    on_device(device, |route| async move {
        keep::restore(&route, restore).await
    })
    .await
}

async fn presence() -> Envelope<Vec<keep::Presence>> {
    if !openlogi_hid::permissions::has_access() {
        return Envelope::error(
            "input_monitoring_denied",
            "macOS Input Monitoring is not granted to this process".to_string(),
        );
    }
    match keep::presences().await {
        Ok(presences) => Envelope::ok(presences),
        Err(error) => Envelope::error(write_error_code(&error), error.to_string()),
    }
}

async fn permission(request: bool) -> Envelope<PermissionReport> {
    if request && !openlogi_hid::permissions::has_access() {
        // `request_access` blocks until the user answers the macOS prompt.
        if let Err(error) =
            tokio::task::spawn_blocking(openlogi_hid::permissions::request_access).await
        {
            return Envelope::error("permission_request_failed", error.to_string());
        }
    }
    Envelope::ok(PermissionReport {
        input_monitoring_granted: openlogi_hid::permissions::has_access(),
    })
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory, Parser};

    use super::{Cli, Command, Switch, WheelArgs, WheelMode};

    #[test]
    fn command_tree_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn permission_only_reads_unless_asked_to_request() {
        let read = Cli::try_parse_from(["raylogi", "permission"]).expect("parses");
        assert!(matches!(
            read.command,
            Command::Permission { request: false }
        ));

        let ask = Cli::try_parse_from(["raylogi", "permission", "--request"]).expect("parses");
        assert!(matches!(ask.command, Command::Permission { request: true }));
    }

    #[test]
    fn a_bare_invocation_is_refused() {
        // The extension always names a command; a bare run must not touch hardware.
        Cli::try_parse_from(["raylogi"]).expect_err("a bare invocation must be refused");
    }

    #[test]
    fn a_restore_without_wheel_options_leaves_the_wheel_alone() {
        let none = WheelArgs {
            mode: None,
            smartshift: None,
            threshold: None,
        };
        assert!(none.change().expect("nothing to refuse").is_none());

        let some = WheelArgs {
            mode: Some(WheelMode::Free),
            smartshift: Some(Switch::On),
            threshold: Some(16),
        };
        assert!(some.change().expect("valid change").is_some());

        let bad = WheelArgs {
            mode: None,
            smartshift: None,
            threshold: Some(1),
        };
        bad.change().expect_err("below the floor");
    }
}
