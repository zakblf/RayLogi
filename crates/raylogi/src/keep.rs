//! Keeping a mouse's settings across power cycles.
//!
//! A mouse forgets its DPI, wheel mode and scroll direction when it powers
//! off. The extension remembers what the user chose; this module tells it,
//! without talking to any device, when a device has (re)connected — a fresh
//! OS node — and puts the remembered settings back in one pass.

use openlogi_core::hid::{DeviceRoute, Dpi, LOGITECH_VENDOR_ID, WriteError, is_receiver_pid};
use serde::Serialize;

use crate::address;
use crate::settings::WheelChange;

/// One directly connected device and the OS node that carries it now.
#[derive(Debug, Serialize)]
pub struct Presence {
    /// The device's address, as `raylogi devices` reports it.
    device: String,
    /// Changes whenever the device disconnects and connects again.
    node: String,
}

/// The Bluetooth and wired Logitech devices connected right now, read from
/// the OS device list alone: no HID++ request, so no device wakes up.
///
/// Receivers are left out: a device behind one reconnects without its
/// receiver's node changing.
pub async fn presences() -> Result<Vec<Presence>, WriteError> {
    let nodes = openlogi_hid::host::backend().enumerate_hidpp().await?;
    let mut presences: Vec<Presence> = Vec::new();
    for node in nodes {
        if node.vendor_id != LOGITECH_VENDOR_ID || is_receiver_pid(node.product_id) {
            continue;
        }
        let device = address::encode(&DeviceRoute::Direct {
            vendor_id: node.vendor_id,
            product_id: node.product_id,
        });
        // One device exposes several HID collections; its first node stands
        // for all of them.
        if presences.iter().any(|presence| presence.device == device) {
            continue;
        }
        presences.push(Presence {
            device,
            node: node.id.to_string(),
        });
    }
    Ok(presences)
}

/// The remembered settings to put back; unset ones are left alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct Restore {
    pub dpi: Option<u16>,
    pub wheel: Option<WheelChange>,
    pub scroll_inverted: Option<bool>,
}

/// What [`restore`] wrote.
#[derive(Debug, Default, Serialize)]
pub struct Restored {
    dpi: Option<u16>,
    wheel: bool,
    scroll_inverted: Option<bool>,
}

/// Write `restore` to the device `route` reaches, on one channel.
pub async fn restore(route: &DeviceRoute, restore: Restore) -> Result<Restored, WriteError> {
    let shared = openlogi_hid::host::open_shared(route).await?;
    let mut restored = Restored::default();
    if let Some(requested) = restore.dpi {
        let info = openlogi_hid::get_dpi_info_on(&shared).await?;
        let dpi = info.capabilities.nearest(Dpi::new(requested));
        openlogi_hid::set_dpi_on(&shared, dpi).await?;
        restored.dpi = Some(dpi.into_inner());
    }
    if let Some(change) = restore.wheel {
        let status = change.apply(openlogi_hid::get_smartshift_status_on(&shared).await?);
        openlogi_hid::set_smartshift_on(&shared, status).await?;
        restored.wheel = true;
    }
    if let Some(inverted) = restore.scroll_inverted {
        openlogi_hid::set_scroll_inversion_on(&shared, inverted).await?;
        restored.scroll_inverted = Some(inverted);
    }
    Ok(restored)
}
