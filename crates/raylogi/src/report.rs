//! The JSON contract between `raylogi` and the Raycast extension.
//!
//! Deliberate projections of OpenLogi's inventory types: only what the
//! extension shows or sends back is exposed. Bump [`SCHEMA_VERSION`] on any
//! change that removes or renames a field; adding one is compatible.

use openlogi_core::device::{
    BatteryInfo, Capabilities, DeviceInventory, DeviceKind, PairedDevice, prettify_codename,
};
use openlogi_core::diagnostics::ConnectionKind;
use openlogi_core::hid::DeviceRoute;
use serde::Serialize;

use crate::address;

/// Version of the envelope and of every payload it carries.
pub const SCHEMA_VERSION: u32 = 1;

/// The single JSON object every `raylogi` command prints.
#[derive(Debug, Serialize)]
pub struct Envelope<T> {
    schema_version: u32,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ErrorBody>,
}

impl<T> Envelope<T> {
    /// A successful result carrying `data`.
    pub fn ok(data: T) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            ok: true,
            data: Some(data),
            error: None,
        }
    }

    /// A failure with a stable machine-readable `code` and a human message.
    pub fn error(code: &'static str, message: String) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            ok: false,
            data: None,
            error: Some(ErrorBody { code, message }),
        }
    }

    /// Whether this envelope reports success.
    pub fn is_ok(&self) -> bool {
        self.ok
    }
}

/// Why a command failed.
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    code: &'static str,
    message: String,
}

/// `raylogi devices`: every HID++ device this host reaches.
#[derive(Debug, Serialize)]
pub struct DevicesReport {
    /// Whether this process may open HID devices. On macOS a `false` here
    /// explains an empty or partial list; elsewhere it is always `true`.
    input_monitoring_granted: bool,
    devices: Vec<DeviceEntry>,
}

impl DevicesReport {
    /// Project an enumeration into the extension's device list.
    pub fn from_inventories(
        inventories: &[DeviceInventory],
        input_monitoring_granted: bool,
    ) -> Self {
        let devices = inventories
            .iter()
            .flat_map(|inventory| {
                inventory
                    .paired
                    .iter()
                    .map(move |device| DeviceEntry::new(inventory, device))
            })
            .collect();
        Self {
            input_monitoring_granted,
            devices,
        }
    }
}

/// `raylogi permission`: the macOS Input Monitoring state of this process.
#[derive(Debug, Serialize)]
pub struct PermissionReport {
    /// Whether this process may open HID devices (always `true` off macOS).
    pub input_monitoring_granted: bool,
}

/// One device as the extension lists it.
#[derive(Debug, Serialize)]
struct DeviceEntry {
    /// Opaque address for later commands; `None` when the device cannot be
    /// addressed (a receiver that reports no unique id).
    id: Option<String>,
    name: String,
    kind: DeviceKind,
    connection: ConnectionKind,
    online: bool,
    battery: Option<BatteryInfo>,
    /// Measured from the device's feature table; `None` until it was probed.
    capabilities: Option<Capabilities>,
}

impl DeviceEntry {
    fn new(inventory: &DeviceInventory, device: &PairedDevice) -> Self {
        let name = device.codename.as_deref().map_or_else(
            || format!("Device in slot {}", device.slot),
            prettify_codename,
        );
        Self {
            id: DeviceRoute::for_slot(inventory, device.slot).map(|route| address::encode(&route)),
            name,
            kind: device.kind,
            connection: ConnectionKind::of_paired(inventory, device),
            online: device.online,
            battery: device.battery.clone(),
            capabilities: device.capabilities,
        }
    }
}

#[cfg(test)]
mod tests {
    use openlogi_core::device::{
        BatteryInfo, BatteryLevel, BatteryStatus, DeviceInventory, DeviceKind, DeviceModelInfo,
        DeviceTransports, PairedDevice, ReceiverInfo,
    };
    use openlogi_core::hid::DIRECT_DEVICE_INDEX;
    use serde_json::{Value, json};

    use super::{DevicesReport, Envelope};

    fn paired(slot: u8, codename: Option<&str>, kind: DeviceKind, online: bool) -> PairedDevice {
        PairedDevice {
            slot,
            codename: codename.map(str::to_string),
            wpid: None,
            kind,
            online,
            battery: None,
            model_info: None,
            capabilities: None,
            settings_revision: 0,
            hidpp10: false,
        }
    }

    fn bolt_receiver(paired: Vec<PairedDevice>) -> DeviceInventory {
        DeviceInventory {
            receiver: ReceiverInfo {
                name: "Logi Bolt Receiver".to_string(),
                vendor_id: 0x046d,
                product_id: 0xc548,
                unique_id: Some("R1".to_string()),
            },
            paired,
        }
    }

    /// A Bluetooth-direct device: the synthetic receiver mirrors the device's
    /// own HID identity, and its product id is the model's Bluetooth slot.
    fn bluetooth_keyboard() -> DeviceInventory {
        let mut device = paired(
            DIRECT_DEVICE_INDEX,
            Some("MX KEYS S"),
            DeviceKind::Keyboard,
            true,
        );
        device.model_info = Some(DeviceModelInfo {
            entity_count: 1,
            serial_number: None,
            unit_id: [0; 4],
            transports: DeviceTransports {
                usb: false,
                equad: true,
                btle: true,
                bluetooth: false,
            },
            model_ids: [0xb378, 0x4382, 0],
            extended_model_id: 0,
        });
        DeviceInventory {
            receiver: ReceiverInfo {
                name: "MX Keys S".to_string(),
                vendor_id: 0x046d,
                product_id: 0xb378,
                unique_id: None,
            },
            paired: vec![device],
        }
    }

    fn json_of(report: DevicesReport) -> Value {
        serde_json::to_value(Envelope::ok(report)).expect("serializes")
    }

    #[test]
    fn lists_receiver_and_direct_devices_with_their_connection() {
        let mut mouse = paired(2, Some("MX Master 3S"), DeviceKind::Mouse, true);
        mouse.battery = Some(BatteryInfo {
            percentage: Some(45),
            level: BatteryLevel::Good,
            status: BatteryStatus::Discharging,
        });
        let inventories = [bolt_receiver(vec![mouse]), bluetooth_keyboard()];

        let value = json_of(DevicesReport::from_inventories(&inventories, true));

        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["ok"], true);
        assert!(value.get("error").is_none(), "a success carries no error");
        assert_eq!(value["data"]["input_monitoring_granted"], true);
        let devices = value["data"]["devices"].as_array().expect("device list");
        assert_eq!(devices.len(), 2);

        assert_eq!(
            devices[0]["id"],
            r#"{"Bolt":{"receiver_uid":"R1","slot":2}}"#
        );
        assert_eq!(devices[0]["name"], "MX Master 3S");
        assert_eq!(devices[0]["kind"], "mouse");
        assert_eq!(devices[0]["connection"], "bolt_receiver");
        assert_eq!(
            devices[0]["battery"],
            json!({ "percentage": 45, "level": "good", "status": "discharging" })
        );

        assert_eq!(
            devices[1]["id"],
            r#"{"Direct":{"vendor_id":1133,"product_id":45944}}"#
        );
        assert_eq!(devices[1]["kind"], "keyboard");
        assert_eq!(devices[1]["connection"], "bluetooth_direct");
        assert_eq!(devices[1]["battery"], Value::Null);
    }

    #[test]
    fn an_unnamed_offline_device_keeps_its_slot_and_reports_no_capabilities() {
        let inventories = [bolt_receiver(vec![paired(
            3,
            None,
            DeviceKind::Unknown,
            false,
        )])];

        let value = json_of(DevicesReport::from_inventories(&inventories, true));
        let device = &value["data"]["devices"][0];

        assert_eq!(device["name"], "Device in slot 3");
        assert_eq!(device["online"], false);
        assert_eq!(device["capabilities"], Value::Null);
    }

    #[test]
    fn a_missing_grant_is_reported_beside_an_empty_list() {
        let value = json_of(DevicesReport::from_inventories(&[], false));

        assert_eq!(value["data"]["input_monitoring_granted"], false);
        assert_eq!(value["data"]["devices"], json!([]));
    }

    #[test]
    fn a_receiver_without_a_unique_id_yields_no_address() {
        let mut inventory = bolt_receiver(vec![paired(
            1,
            Some("MX Master 3S"),
            DeviceKind::Mouse,
            true,
        )]);
        inventory.receiver.unique_id = None;

        let value = json_of(DevicesReport::from_inventories(&[inventory], true));

        assert_eq!(value["data"]["devices"][0]["id"], Value::Null);
    }

    #[test]
    fn errors_carry_a_code_and_no_data() {
        let envelope: Envelope<DevicesReport> =
            Envelope::error("enumeration_failed", "no HID backend".to_string());

        assert!(!envelope.is_ok(), "an error envelope is not ok");
        assert_eq!(
            serde_json::to_value(envelope).expect("serializes"),
            json!({
                "schema_version": 1,
                "ok": false,
                "error": { "code": "enumeration_failed", "message": "no HID backend" }
            })
        );
    }
}
