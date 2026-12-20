//! The device address the extension hands back to `raylogi`.
//!
//! Opaque to the extension: it stores the string from `raylogi devices` and
//! passes it to `--device` unchanged. The address is the route's own serde
//! form, so it round-trips exactly — Bolt and Unifying routes, which display
//! alike, stay distinct — and no second encoding of a route exists.

use openlogi_core::hid::DeviceRoute;

/// The address `raylogi devices` reports for `route`.
pub fn encode(route: &DeviceRoute) -> String {
    // A route holds only strings and integers; serializing it cannot fail.
    serde_json::to_string(route).unwrap_or_default()
}

/// The route an address from [`encode`] names, or `None` when `address` was
/// not produced by it.
pub fn decode(address: &str) -> Option<DeviceRoute> {
    serde_json::from_str(address).ok()
}

#[cfg(test)]
mod tests {
    use openlogi_core::hid::DeviceRoute;

    use super::{decode, encode};

    #[test]
    fn every_listed_route_round_trips() {
        let routes = [
            DeviceRoute::Bolt {
                receiver_uid: "R1".to_string(),
                slot: 2,
            },
            DeviceRoute::Unifying {
                receiver_uid: "R1".to_string(),
                slot: 2,
            },
            DeviceRoute::Direct {
                vendor_id: 0x046d,
                product_id: 0xb369,
            },
        ];
        for route in routes {
            assert_eq!(decode(&encode(&route)), Some(route));
        }
    }

    #[test]
    fn a_foreign_string_is_no_address() {
        assert_eq!(decode("direct 046d:b369"), None);
        assert_eq!(decode(""), None);
    }
}
