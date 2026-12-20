import { Action, ActionPanel, Icon, Keyboard, List, showToast, Toast } from "@raycast/api";
import { showFailureToast } from "@raycast/utils";
import { INPUT_MONITORING_SETTINGS } from "../lib/format";
import { requestInputMonitoring } from "../lib/raylogi";

/** Shown while Raycast lacks macOS Input Monitoring, which every HID read needs. */
export function PermissionEmptyView({ onGranted }: { onGranted: () => void }) {
  return (
    <List.EmptyView
      icon={Icon.Lock}
      title="Allow Input Monitoring for Raycast"
      description={
        "macOS only lets apps with Input Monitoring talk to your Logitech devices.\n" +
        "Turn on Raycast in Privacy & Security → Input Monitoring, then quit and reopen Raycast."
      }
      actions={
        <ActionPanel>
          <Action
            title="Request Access"
            icon={Icon.Lock}
            onAction={async () => {
              try {
                const { input_monitoring_granted } = await requestInputMonitoring();
                if (input_monitoring_granted) {
                  await showToast({ style: Toast.Style.Success, title: "Access granted" });
                  onGranted();
                } else {
                  await showToast({
                    style: Toast.Style.Failure,
                    title: "Not granted yet",
                    message: "Turn on Raycast in Input Monitoring, then reopen Raycast.",
                  });
                }
              } catch (error) {
                await showFailureToast(error, { title: "Couldn't request access" });
              }
            }}
          />
          <Action.Open title="Open Input Monitoring Settings" icon={Icon.Gear} target={INPUT_MONITORING_SETTINGS} />
          <Action
            title="Check Again"
            icon={Icon.ArrowClockwise}
            shortcut={Keyboard.Shortcut.Common.Refresh}
            onAction={onGranted}
          />
        </ActionPanel>
      }
    />
  );
}
