/** How devices, connections and batteries read and look in Raycast. */

import { Color, Icon, Image } from "@raycast/api";
import type { Battery, ConnectionKind, Device, DeviceKind } from "./raylogi";

export const INPUT_MONITORING_SETTINGS = "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";

export function kindIcon(kind: DeviceKind): Image.ImageLike {
  switch (kind) {
    case "mouse":
    case "trackball":
    case "touchpad":
      return Icon.Mouse;
    case "keyboard":
    case "numpad":
      return Icon.Keyboard;
    case "headset":
      return Icon.Headphones;
    case "camera":
      return Icon.Camera;
    default:
      return Icon.Devices;
  }
}

export function connectionLabel(connection: ConnectionKind): string {
  switch (connection) {
    case "bolt_receiver":
      return "Bolt";
    case "unifying_receiver":
      return "Unifying";
    case "nano_receiver":
      return "Nano receiver";
    case "lightspeed_receiver":
      return "Lightspeed";
    case "bluetooth_direct":
      return "Bluetooth";
    case "wired":
      return "USB";
    default:
      return "Unknown";
  }
}

export function connectionIcon(connection: ConnectionKind): Image.ImageLike {
  switch (connection) {
    case "bluetooth_direct":
      return Icon.Bluetooth;
    case "wired":
      return Icon.Plug;
    case "unknown":
      return Icon.QuestionMarkCircle;
    default:
      // Bolt, Unifying, Nano and Lightspeed all ride a USB receiver.
      return Icon.Wifi;
  }
}

export function isCharging(battery: Battery): boolean {
  return battery.status === "charging" || battery.status === "charging_slow";
}

/** "30%", or the coarse level when the device reports no percentage. */
export function batteryText(battery: Battery): string {
  if (battery.percentage !== null) {
    return `${battery.percentage}%`;
  }
  return battery.level === "unknown" ? "—" : capitalize(battery.level);
}

export function batteryColor(battery: Battery): Color {
  if (isCharging(battery) || battery.status === "full") {
    return Color.Green;
  }
  switch (battery.level) {
    case "critical":
      return Color.Red;
    case "low":
      return Color.Orange;
    default:
      return Color.PrimaryText;
  }
}

export function batteryIcon(battery: Battery): Image.ImageLike {
  const source = isCharging(battery) ? Icon.BatteryCharging : Icon.Battery;
  return { source, tintColor: batteryColor(battery) };
}

export function batteryStatusLabel(battery: Battery): string {
  switch (battery.status) {
    case "discharging":
      return "On battery";
    case "charging":
      return "Charging";
    case "charging_slow":
      return "Charging slowly";
    case "full":
      return "Fully charged";
    case "error":
      return "Battery error";
    default:
      return "Unknown";
  }
}

/** Whether a battery needs the user's attention. */
export function isBatteryLow(battery: Battery): boolean {
  return !isCharging(battery) && (battery.level === "low" || battery.level === "critical");
}

/** The device whose battery is lowest, for the menu bar title. */
export function lowestBattery(devices: Device[]): Device | undefined {
  return devices
    .filter((device) => device.online && device.battery?.percentage != null)
    .sort((a, b) => (a.battery?.percentage ?? 0) - (b.battery?.percentage ?? 0))[0];
}

const CAPABILITY_LABELS: Record<string, string> = {
  pointer: "DPI",
  report_rate: "Report rate",
  hires_wheel: "Hi-res wheel",
  thumbwheel: "Thumb wheel",
  scroll_inversion: "Scroll direction",
  haptic_feedback: "Haptics",
  force_sensing: "Force sensing",
  buttons: "Button remapping",
  backlight: "Backlight",
  lighting: "RGB lighting",
  fn_lock: "Fn lock",
  os_layout: "OS layout",
  disable_keys: "Disable keys",
  easy_switch: "Easy-Switch",
  onboard_profiles: "Onboard profiles",
};

/** The device's supported features, in a stable, readable order. */
export function capabilityLabels(device: Device): string[] {
  const capabilities = device.capabilities ?? {};
  return Object.entries(CAPABILITY_LABELS)
    .filter(([key]) => capabilities[key])
    .map(([, label]) => label);
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}
