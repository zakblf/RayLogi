//! `raylogi`: the one-shot backend of the RayLogi Raycast extension.
//!
//! Every invocation enumerates the host's HID++ devices itself, does one job,
//! prints exactly one JSON envelope on stdout and exits. Nothing stays
//! resident and no OpenLogi agent is involved, so on macOS the Input
//! Monitoring grant that counts is the one held by whoever launched this
//! process (Raycast, when the extension runs it). Logs go to stderr.

use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod report;

use report::{DevicesReport, Envelope, PermissionReport};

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
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    openlogi_core::logging::init_stderr();
    let cli = Cli::parse();
    let (json, ok) = match cli.command {
        Command::Devices => render(&devices().await),
        Command::Permission { request } => render(&permission(request).await),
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

    use super::{Cli, Command};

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
}
