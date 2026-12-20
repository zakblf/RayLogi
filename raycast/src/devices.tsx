import { Action, ActionPanel, Cache, Color, Icon, Keyboard, launchCommand, LaunchType, List } from "@raycast/api";
import { showFailureToast, useCachedPromise } from "@raycast/utils";
import { useEffect, useState } from "react";
import { PermissionEmptyView } from "./components/permission";
import { DeviceSettings } from "./components/settings";
import {
  batteryColor,
  batteryIcon,
  batteryStatusLabel,
  batteryText,
  capabilityLabels,
  connectionIcon,
  connectionLabel,
  kindIcon,
} from "./lib/format";
import { cachedSettings, type Device, type DevicesReport, listDevices, readSettings } from "./lib/raylogi";

const cache = new Cache();
const KEEP_OFFERED_KEY = "keep:offered";

export default function Command() {
  const [showingDetail, setShowingDetail] = useState(false);
  const [keepOffered, setKeepOffered] = useState(() => cache.has(KEEP_OFFERED_KEY));
  // The cached list shows at once; the fresh read (a few seconds over
  // Bluetooth) replaces it when it lands.
  const { data, isLoading, revalidate, error } = useCachedPromise(listDevices, [], {
    onError: (error) => {
      showFailureToast(error, { title: "Couldn't read your devices" });
    },
  });

  usePrefetchedSettings(isLoading ? undefined : data);

  if (data && !data.input_monitoring_granted) {
    return (
      <List isLoading={isLoading}>
        <PermissionEmptyView onGranted={revalidate} />
      </List>
    );
  }

  const devices = data?.devices ?? [];
  const online = devices.filter((device) => device.online);
  const offline = devices.filter((device) => !device.online);
  const refresh = (
    <Action
      title="Refresh"
      icon={Icon.ArrowClockwise}
      shortcut={Keyboard.Shortcut.Common.Refresh}
      onAction={revalidate}
    />
  );

  return (
    <List isLoading={isLoading} isShowingDetail={showingDetail && devices.length > 0}>
      {devices.length === 0 && !isLoading ? (
        <List.EmptyView
          icon={error ? Icon.Warning : Icon.Devices}
          title={error ? "Couldn't read your devices" : "No Logitech devices found"}
          description={
            error ? error.message : "Turn your device on, or wake it with a click or a key press, then refresh."
          }
          actions={<ActionPanel>{refresh}</ActionPanel>}
        />
      ) : null}
      {!keepOffered && online.some((device) => device.capabilities?.pointer) ? (
        <List.Section title="Suggestion">
          <List.Item
            icon={Icon.Pin}
            title="Keep My Settings"
            subtitle="Your mouse forgets its DPI and wheel settings when it turns off. Put them back automatically?"
            actions={
              <ActionPanel>
                <Action
                  title="Turn on"
                  icon={Icon.Check}
                  onAction={async () => {
                    cache.set(KEEP_OFFERED_KEY, "on");
                    setKeepOffered(true);
                    await launchCommand({ name: "keep-settings", type: LaunchType.UserInitiated });
                  }}
                />
                <Action
                  title="Not Now"
                  icon={Icon.XMarkCircle}
                  onAction={() => {
                    cache.set(KEEP_OFFERED_KEY, "declined");
                    setKeepOffered(true);
                  }}
                />
              </ActionPanel>
            }
          />
        </List.Section>
      ) : null}
      <List.Section title="Connected">
        {online.map((device, index) => (
          <DeviceItem
            key={device.id ?? `online-${index}`}
            device={device}
            showingDetail={showingDetail}
            onToggleDetail={() => setShowingDetail((value) => !value)}
            refresh={refresh}
          />
        ))}
      </List.Section>
      <List.Section title="Offline">
        {offline.map((device, index) => (
          <DeviceItem
            key={device.id ?? `offline-${index}`}
            device={device}
            showingDetail={showingDetail}
            onToggleDetail={() => setShowingDetail((value) => !value)}
            refresh={refresh}
          />
        ))}
      </List.Section>
    </List>
  );
}

/**
 * Read the settings of each connected device never opened before, one after
 * another, so its settings screen opens on a cached answer instead of a wait.
 */
function usePrefetchedSettings(report: DevicesReport | undefined) {
  useEffect(() => {
    let cancelled = false;
    const pending = (report?.devices ?? []).filter(
      (device) => device.online && device.id && !cachedSettings(device.id),
    );
    (async () => {
      for (const device of pending) {
        if (cancelled || !device.id) return;
        // A failed prefetch is retried when the screen opens.
        await readSettings(device.id).catch(() => undefined);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [report]);
}

function DeviceItem(props: {
  device: Device;
  showingDetail: boolean;
  onToggleDetail: () => void;
  refresh: React.ReactElement;
}) {
  const { device, showingDetail } = props;
  const connection = connectionLabel(device.connection);
  const accessories: List.Item.Accessory[] = [];
  if (!showingDetail) {
    if (!device.online) {
      accessories.push({ tag: { value: "Offline", color: Color.SecondaryText } });
    } else if (device.battery) {
      accessories.push({
        text: { value: batteryText(device.battery), color: batteryColor(device.battery) },
        icon: batteryIcon(device.battery),
        tooltip: batteryStatusLabel(device.battery),
      });
    }
    accessories.push({ icon: connectionIcon(device.connection), tooltip: connection });
  }

  return (
    <List.Item
      icon={kindIcon(device.kind)}
      title={device.name}
      subtitle={showingDetail ? undefined : connection}
      accessories={accessories}
      detail={<DeviceDetail device={device} />}
      actions={
        <ActionPanel>
          {device.online && device.id ? (
            <Action.Push title="Open Settings" icon={Icon.Gear} target={<DeviceSettings device={device} />} />
          ) : null}
          <Action
            title={showingDetail ? "Hide Details" : "Show Details"}
            icon={Icon.Sidebar}
            onAction={props.onToggleDetail}
          />
          {props.refresh}
        </ActionPanel>
      }
    />
  );
}

function DeviceDetail({ device }: { device: Device }) {
  const features = capabilityLabels(device);
  return (
    <List.Item.Detail
      metadata={
        <List.Item.Detail.Metadata>
          <List.Item.Detail.Metadata.Label title="Name" text={device.name} icon={kindIcon(device.kind)} />
          <List.Item.Detail.Metadata.Label
            title="Connection"
            text={connectionLabel(device.connection)}
            icon={connectionIcon(device.connection)}
          />
          <List.Item.Detail.Metadata.Label title="Status" text={device.online ? "Connected" : "Offline"} />
          {device.battery ? (
            <>
              <List.Item.Detail.Metadata.Label
                title="Battery"
                text={{ value: batteryText(device.battery), color: batteryColor(device.battery) }}
                icon={batteryIcon(device.battery)}
              />
              <List.Item.Detail.Metadata.Label title="Power" text={batteryStatusLabel(device.battery)} />
            </>
          ) : null}
          <List.Item.Detail.Metadata.Separator />
          {features.length > 0 ? (
            <List.Item.Detail.Metadata.TagList title="Features">
              {features.map((feature) => (
                <List.Item.Detail.Metadata.TagList.Item key={feature} text={feature} />
              ))}
            </List.Item.Detail.Metadata.TagList>
          ) : (
            <List.Item.Detail.Metadata.Label title="Features" text="Not read yet" />
          )}
        </List.Item.Detail.Metadata>
      }
    />
  );
}
