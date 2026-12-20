import { Color, Icon, Keyboard, launchCommand, LaunchType, MenuBarExtra, open } from "@raycast/api";
import { useCachedPromise } from "@raycast/utils";
import {
  batteryIcon,
  batteryStatusLabel,
  batteryText,
  connectionLabel,
  INPUT_MONITORING_SETTINGS,
  isBatteryLow,
  kindIcon,
  lowestBattery,
} from "./lib/format";
import { listDevices } from "./lib/raylogi";

export default function Command() {
  // Refreshed by the command's interval (package.json): reading a battery
  // wakes the device, so the menu bar keeps the last reading in between.
  const { data, isLoading, error, revalidate } = useCachedPromise(listDevices);

  const devices = data?.devices ?? [];
  const lowest = lowestBattery(devices);
  const anyLow = devices.some((device) => device.online && device.battery && isBatteryLow(device.battery));
  const title = lowest?.battery ? batteryText(lowest.battery) : undefined;

  return (
    <MenuBarExtra
      isLoading={isLoading}
      icon={{ source: Icon.Mouse, tintColor: anyLow ? Color.Orange : undefined }}
      title={title}
      tooltip={lowest ? `Lowest battery: ${lowest.name}` : "Logitech Battery"}
    >
      {data && !data.input_monitoring_granted ? (
        <MenuBarExtra.Item
          title="Allow Input Monitoring for Raycast…"
          icon={Icon.Lock}
          onAction={() => open(INPUT_MONITORING_SETTINGS)}
        />
      ) : null}
      {error ? <MenuBarExtra.Item title="Couldn't read your devices" icon={Icon.Warning} /> : null}
      {data?.input_monitoring_granted && devices.length === 0 ? (
        <MenuBarExtra.Item title="No Logitech devices found" />
      ) : null}
      <MenuBarExtra.Section>
        {devices.map((device, index) => (
          <MenuBarExtra.Item
            key={device.id ?? index}
            icon={device.online && device.battery ? batteryIcon(device.battery) : kindIcon(device.kind)}
            title={device.name}
            subtitle={
              device.online
                ? device.battery
                  ? `${batteryText(device.battery)} · ${batteryStatusLabel(device.battery)}`
                  : connectionLabel(device.connection)
                : "Offline"
            }
            onAction={() => launchCommand({ name: "devices", type: LaunchType.UserInitiated })}
          />
        ))}
      </MenuBarExtra.Section>
      <MenuBarExtra.Section>
        <MenuBarExtra.Item
          title="Refresh"
          icon={Icon.ArrowClockwise}
          shortcut={Keyboard.Shortcut.Common.Refresh}
          onAction={revalidate}
        />
        <MenuBarExtra.Item
          title="Open Logitech Devices"
          icon={Icon.AppWindowList}
          shortcut={Keyboard.Shortcut.Common.Open}
          onAction={() => launchCommand({ name: "devices", type: LaunchType.UserInitiated })}
        />
      </MenuBarExtra.Section>
    </MenuBarExtra>
  );
}
