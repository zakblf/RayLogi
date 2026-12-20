import { Cache, environment, LaunchType, showHUD } from "@raycast/api";
import { showFailureToast } from "@raycast/utils";
import { keptSettings, listPresence, restoreSettings } from "./lib/raylogi";

const cache = new Cache();
const NODES_KEY = "keep:nodes";

/**
 * Put remembered mouse settings back after the mouse reconnects.
 *
 * Runs in the background every minute. Each run reads only the macOS device
 * list, which wakes no device; a device whose OS node changed since the last
 * run has reconnected, and only then are its settings written.
 */
export default async function Command() {
  const userInitiated = environment.launchType === LaunchType.UserInitiated;
  try {
    const seen: Record<string, string> = JSON.parse(cache.get(NODES_KEY) ?? "{}");
    const next: Record<string, string> = {};
    let restored = 0;
    for (const { device, node } of await listPresence()) {
      const kept = keptSettings(device);
      if (kept && seen[device] !== node) {
        try {
          await restoreSettings(device, kept);
          restored += 1;
        } catch {
          // The device may still be settling after connecting: leave its node
          // unrecorded so the next run tries again.
          continue;
        }
      }
      next[device] = node;
    }
    cache.set(NODES_KEY, JSON.stringify(next));
    if (userInitiated) {
      await showHUD(
        restored > 0
          ? `Restored settings on ${restored} device${restored > 1 ? "s" : ""}. Keeping them from now on`
          : "Keeping your mouse settings from now on",
      );
    }
  } catch (error) {
    if (userInitiated) {
      await showFailureToast(error, { title: "Couldn't keep your settings" });
    }
  }
}
