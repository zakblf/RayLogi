# RayLogi for Raycast

Battery, settings and controls for Logitech mice and keyboards, straight from
Raycast — no Logi Options+, and no OpenLogi running in the background. Works
over Bolt, Unifying, Bluetooth and USB.

| Command | What it does |
|---|---|
| Logitech Devices | Lists your devices with their connection, battery and features. |
| Logitech Battery | Shows the lowest battery in the menu bar (refreshed every 15 min). |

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
