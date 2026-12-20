import { showHUD } from "@raycast/api";
import { showFailureToast } from "@raycast/utils";
import { cachedDevices, type Device, listDevices, RaylogiError, setBacklight } from "./lib/raylogi";

/** Flip the backlight of the first connected keyboard that has one. */
export default async function Command() {
  try {
    // The cached list keeps the hotkey instant; a fresh read happens only
    // when no list was read yet or the cached keyboard no longer answers.
    const cached = backlitKeyboard(cachedDevices()?.devices);
    if (cached) {
      try {
        await toggle(cached);
        return;
      } catch (error) {
        if (!(error instanceof RaylogiError && error.code === "device_unreachable")) {
          throw error;
        }
      }
    }
    const fresh = backlitKeyboard((await listDevices()).devices);
    if (fresh) {
      await toggle(fresh);
    } else {
      await showHUD("No keyboard with a backlight is connected");
    }
  } catch (error) {
    await showFailureToast(error, { title: "Couldn't change the backlight" });
  }
}

async function toggle(keyboard: Device & { id: string }) {
  const state = await setBacklight(keyboard.id, { toggle: true });
  await showHUD(`${keyboard.name} backlight ${state.enabled ? "on" : "off"}`);
}

function backlitKeyboard(devices: Device[] | undefined): (Device & { id: string }) | undefined {
  return devices?.find(
    (device): device is Device & { id: string } =>
      device.online && device.id !== null && device.capabilities?.backlight === true,
  );
}
