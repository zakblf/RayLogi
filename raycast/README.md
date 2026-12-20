# RayLogi for Raycast

Battery, settings and controls for Logitech mice and keyboards, straight from
Raycast — no Logi Options+, and no OpenLogi running in the background. Works
over Bolt, Unifying, Bluetooth and USB.

| Command | What it does |
|---|---|
| Logitech Devices | Lists your devices with their connection and battery. Open a device to change its DPI, SmartShift, scroll direction, backlight or Fn lock. |
| Toggle Keyboard Backlight | Turns your keyboard backlight on or off — give it a hotkey. |
| Keep My Settings | Puts your mouse's DPI, wheel and scroll settings back each time it turns back on. Runs in the background once opened. |

A mouse keeps DPI, SmartShift and scroll direction only until it powers off;
keyboard backlight and Fn lock stay set on their own. Keep My Settings checks
the macOS device list every minute — which wakes no device — and writes the
settings you chose only when a mouse has reconnected. It covers Bluetooth and
USB devices; a device behind a Bolt or Unifying receiver is not followed yet.

## How it works

The extension bundles `raylogi`, a small binary built from this repository
(`crates/raylogi`) on top of OpenLogi's HID++ layer. Each command runs it
once; it talks to the devices, prints one JSON object and exits.

## Setup (development)

Requires Rust (`rustup`) and Node.js.

```sh
cd raycast
npm install
npm run binary   # builds crates/raylogi and copies it into assets/
npm run dev      # opens the extension in Raycast
```

On first use, macOS asks Raycast for **Input Monitoring** (Privacy &
Security → Input Monitoring). Turn Raycast on there, then quit and reopen
Raycast. Without it, macOS hides every Logitech device from the extension.
