# RayLogi for Raycast

Battery, settings and controls for Logitech mice and keyboards, straight from
Raycast — no Logi Options+, and no OpenLogi running in the background. Works
over Bolt, Unifying, Bluetooth and USB.

| Command | What it does |
|---|---|
| Logitech Devices | Lists your devices with their connection and battery. Open a device to change its DPI, SmartShift, scroll direction, backlight or Fn lock. |
| Toggle Keyboard Backlight | Turns your keyboard backlight on or off — give it a hotkey. |

Mouse settings (DPI, SmartShift, scroll direction) live in the mouse's memory
until it powers off; keyboard backlight and Fn lock stay set.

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
