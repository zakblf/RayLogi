import { Action, ActionPanel, Color, Icon, Keyboard, List, showToast, Toast } from "@raycast/api";
import { showFailureToast, useCachedPromise } from "@raycast/utils";
import { kindIcon } from "../lib/format";
import {
  type BacklightChange,
  type Device,
  readSettings,
  setBacklight,
  setDpi,
  setFnLock,
  setScrollInverted,
  setWheel,
  type SettingsReport,
} from "../lib/raylogi";

/** DPI steps offered in the menu, snapped by the mouse to what it supports. */
const DPI_PRESETS = [400, 800, 1000, 1200, 1600, 2000, 2400, 3200, 4000, 6400, 8000];

/** SmartShift release speeds, in quarter turns per second (16 is the factory default). */
const RELEASE_SPEEDS = [
  { threshold: 8, label: "Very easy (2 turns/s)" },
  { threshold: 12, label: "Easy (3 turns/s)" },
  { threshold: 16, label: "Default (4 turns/s)" },
  { threshold: 24, label: "Firm (6 turns/s)" },
  { threshold: 40, label: "Very firm (10 turns/s)" },
];

export function DeviceSettings({ device }: { device: Device }) {
  const address = device.id ?? "";
  const { data, isLoading, revalidate, mutate } = useCachedPromise(readSettings, [address], {
    execute: device.id !== null,
    failureToastOptions: { title: "Couldn't read the settings" },
  });

  /** Run one change, show its outcome, then re-read so the list shows what the device holds. */
  async function change(title: string, write: () => Promise<unknown>) {
    const toast = await showToast({ style: Toast.Style.Animated, title });
    try {
      await mutate(write());
      toast.style = Toast.Style.Success;
    } catch (error) {
      toast.hide();
      await showFailureToast(error, { title: "Couldn't change the setting" });
    }
  }

  const refresh = (
    <Action
      title="Refresh"
      icon={Icon.ArrowClockwise}
      shortcut={Keyboard.Shortcut.Common.Refresh}
      onAction={revalidate}
    />
  );
  const settings = data;
  const empty =
    settings &&
    !settings.dpi &&
    !settings.wheel &&
    !settings.scroll &&
    settings.fn_lock === null &&
    !settings.backlight;

  return (
    <List isLoading={isLoading} navigationTitle={device.name}>
      {empty ? (
        <List.EmptyView
          icon={kindIcon(device.kind)}
          title="Nothing to adjust yet"
          description="RayLogi doesn't offer settings for this device yet."
          actions={<ActionPanel>{refresh}</ActionPanel>}
        />
      ) : null}
      {settings ? <PointerSection settings={settings} address={address} change={change} refresh={refresh} /> : null}
      {settings ? <KeyboardSection settings={settings} address={address} change={change} refresh={refresh} /> : null}
      {settings && settings.unreadable.length > 0 ? (
        <List.Section title="Didn't answer">
          {settings.unreadable.map((name) => (
            <List.Item
              key={name}
              icon={{ source: Icon.Warning, tintColor: Color.Orange }}
              title={name}
              subtitle="Wake the device and refresh"
              actions={<ActionPanel>{refresh}</ActionPanel>}
            />
          ))}
        </List.Section>
      ) : null}
    </List>
  );
}

interface SectionProps {
  settings: SettingsReport;
  address: string;
  change: (title: string, write: () => Promise<unknown>) => Promise<void>;
  refresh: React.ReactElement;
}

function PointerSection({ settings, address, change, refresh }: SectionProps) {
  const { dpi, wheel, scroll } = settings;
  if (!dpi && !wheel && !scroll) {
    return null;
  }
  return (
    <List.Section title="Pointer & Scrolling" subtitle="Resets when the mouse turns off">
      {dpi ? (
        <List.Item
          icon={Icon.Gauge}
          title="Pointer Speed"
          subtitle={`${dpi.current} DPI`}
          actions={
            <ActionPanel>
              <ActionPanel.Submenu title="Set DPI…" icon={Icon.Gauge}>
                {dpiChoices(dpi.values).map((value) => (
                  <Action
                    key={value}
                    title={`${value} DPI`}
                    icon={value === dpi.current ? Icon.CheckCircle : Icon.Circle}
                    onAction={() => change(`Setting ${value} DPI…`, () => setDpi(address, value))}
                  />
                ))}
              </ActionPanel.Submenu>
              {refresh}
            </ActionPanel>
          }
        />
      ) : null}
      {wheel ? (
        <>
          <List.Item
            icon={Icon.CircleProgress}
            title="Scroll Wheel"
            subtitle={wheel.mode === "ratchet" ? "Ratchet" : "Free spin"}
            actions={
              <ActionPanel>
                <Action
                  title={wheel.mode === "ratchet" ? "Switch to Free Spin" : "Switch to Ratchet"}
                  icon={Icon.Switch}
                  onAction={() =>
                    change("Changing the wheel…", () =>
                      setWheel(address, { mode: wheel.mode === "ratchet" ? "free" : "ratchet" }),
                    )
                  }
                />
                {refresh}
              </ActionPanel>
            }
          />
          <List.Item
            icon={Icon.Bolt}
            title="SmartShift"
            subtitle={wheel.smartshift ? releaseLabel(wheel.threshold) : "Off"}
            accessories={[{ tag: onOffTag(wheel.smartshift) }]}
            actions={
              <ActionPanel>
                <Action
                  title={wheel.smartshift ? "Turn SmartShift off" : "Turn SmartShift on"}
                  icon={Icon.Switch}
                  onAction={() =>
                    change("Changing SmartShift…", () =>
                      setWheel(address, { smartshift: wheel.smartshift ? "off" : "on" }),
                    )
                  }
                />
                <ActionPanel.Submenu title="Release Speed…" icon={Icon.Gauge}>
                  {RELEASE_SPEEDS.map(({ threshold, label }) => (
                    <Action
                      key={threshold}
                      title={label}
                      icon={threshold === wheel.threshold ? Icon.CheckCircle : Icon.Circle}
                      onAction={() => change("Changing SmartShift…", () => setWheel(address, { threshold }))}
                    />
                  ))}
                </ActionPanel.Submenu>
                {refresh}
              </ActionPanel>
            }
          />
        </>
      ) : null}
      {scroll ? (
        <List.Item
          icon={Icon.ArrowUp}
          title="Scroll Direction"
          subtitle={scroll.inverted ? "Natural" : "Standard"}
          actions={
            <ActionPanel>
              <Action
                title={scroll.inverted ? "Use Standard Scrolling" : "Use Natural Scrolling"}
                icon={Icon.Switch}
                onAction={() =>
                  change("Changing the scroll direction…", () =>
                    setScrollInverted(address, scroll.inverted ? "off" : "on"),
                  )
                }
              />
              {refresh}
            </ActionPanel>
          }
        />
      ) : null}
    </List.Section>
  );
}

function KeyboardSection({ settings, address, change, refresh }: SectionProps) {
  const { backlight, fn_lock } = settings;
  if (!backlight && fn_lock === null) {
    return null;
  }
  const backlightChange = (title: string, value: BacklightChange) => change(title, () => setBacklight(address, value));
  return (
    <List.Section title="Keyboard">
      {backlight ? (
        <>
          <List.Item
            icon={backlight.enabled ? Icon.LightBulb : Icon.LightBulbOff}
            title="Backlight"
            subtitle={backlightLabel(backlight)}
            accessories={[{ tag: onOffTag(backlight.enabled) }]}
            actions={
              <ActionPanel>
                <Action
                  title={backlight.enabled ? "Turn Backlight off" : "Turn Backlight on"}
                  icon={Icon.Switch}
                  onAction={() => backlightChange("Changing the backlight…", { set: backlight.enabled ? "off" : "on" })}
                />
                {backlight.controls.includes("level") && backlight.levels > 2 ? (
                  <ActionPanel.Submenu title="Brightness…" icon={Icon.Sun}>
                    {/* Level 0 is dark; the lit levels run 1 through levels - 1. */}
                    {Array.from({ length: backlight.levels - 1 }, (_, index) => index + 1).map((level) => (
                      <Action
                        key={level}
                        title={`Level ${level} of ${backlight.levels - 1}`}
                        icon={!backlight.automatic && level === backlight.level ? Icon.CheckCircle : Icon.Circle}
                        onAction={() => backlightChange("Changing the brightness…", { level })}
                      />
                    ))}
                  </ActionPanel.Submenu>
                ) : null}
                {backlight.controls.includes("automatic") ? (
                  <Action
                    title={backlight.automatic ? "Turn Automatic Brightness off" : "Turn Automatic Brightness on"}
                    icon={Icon.Wand}
                    onAction={() =>
                      backlightChange("Changing the brightness…", { automatic: backlight.automatic ? "off" : "on" })
                    }
                  />
                ) : null}
                {refresh}
              </ActionPanel>
            }
          />
        </>
      ) : null}
      {fn_lock !== null ? (
        <List.Item
          icon={Icon.Keyboard}
          title="Fn Lock"
          subtitle={fn_lock ? "Top row sends F1–F12" : "Top row sends media keys"}
          accessories={[{ tag: onOffTag(fn_lock) }]}
          actions={
            <ActionPanel>
              <Action
                title={fn_lock ? "Turn Fn Lock off" : "Turn Fn Lock on"}
                icon={Icon.Switch}
                onAction={() => change("Changing Fn lock…", () => setFnLock(address, fn_lock ? "off" : "on"))}
              />
              {refresh}
            </ActionPanel>
          }
        />
      ) : null}
    </List.Section>
  );
}

/** The presets inside the sensor's range, plus the current value's neighbours at both ends. */
function dpiChoices(values: number[]): number[] {
  if (values.length <= DPI_PRESETS.length) {
    return values;
  }
  const min = values[0];
  const max = values[values.length - 1];
  const inRange = DPI_PRESETS.filter((value) => value >= min && value <= max);
  return Array.from(new Set([min, ...inRange, max]));
}

function releaseLabel(threshold: number | null): string {
  const preset = RELEASE_SPEEDS.find((speed) => speed.threshold === threshold);
  if (preset) return preset.label;
  return threshold === null ? "On" : `Releases at ${threshold / 4} turns/s`;
}

function backlightLabel(backlight: SettingsReport["backlight"] & object): string {
  if (!backlight.enabled) return "Off";
  if (backlight.automatic) return "Automatic brightness";
  return backlight.levels > 2 ? `Level ${backlight.level} of ${backlight.levels - 1}` : "On";
}

function onOffTag(on: boolean): { value: string; color: Color } {
  return { value: on ? "On" : "Off", color: on ? Color.Green : Color.SecondaryText };
}
