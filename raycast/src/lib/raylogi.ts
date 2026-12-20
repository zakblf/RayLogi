/**
 * The bridge to the bundled `raylogi` binary.
 *
 * Every call spawns `raylogi` once, reads the single JSON envelope it prints,
 * and returns its payload. The types below mirror `crates/raylogi/src/report.rs`;
 * keep them in step with `SCHEMA_VERSION` there.
 */

import { Cache, environment, getPreferenceValues } from "@raycast/api";
import { execFile } from "node:child_process";
import { accessSync, chmodSync, constants } from "node:fs";
import { join } from "node:path";

/** The envelope version this extension understands. */
const SCHEMA_VERSION = 1;

/** What raylogi logs in development: its own steps and every HID++ request. */
const DEV_LOG_FILTER = "raylogi=debug,openlogi_device=debug,openlogi_hid=debug,hidpp=trace";

/** How long one `raylogi` run may take before it is abandoned. */
const TIMEOUT_MS = 40_000;

export type DeviceKind =
  | "mouse"
  | "keyboard"
  | "numpad"
  | "presenter"
  | "remote"
  | "trackball"
  | "touchpad"
  | "tablet"
  | "gamepad"
  | "joystick"
  | "headset"
  | "camera"
  | "unknown";

export type ConnectionKind =
  | "bolt_receiver"
  | "unifying_receiver"
  | "nano_receiver"
  | "lightspeed_receiver"
  | "bluetooth_direct"
  | "wired"
  | "unknown";

export type BatteryLevel = "critical" | "low" | "good" | "full" | "unknown";

export type BatteryStatus = "discharging" | "charging" | "charging_slow" | "full" | "error" | "unknown";

export interface Battery {
  /** `null` when the device only reports a coarse level. */
  percentage: number | null;
  level: BatteryLevel;
  status: BatteryStatus;
}

/** Feature flags measured from the device's feature table. */
export type Capabilities = Record<string, boolean>;

export interface Device {
  /** Opaque address for later commands; `null` when it cannot be addressed. */
  id: string | null;
  name: string;
  kind: DeviceKind;
  connection: ConnectionKind;
  online: boolean;
  battery: Battery | null;
  /** `null` until the device was probed. */
  capabilities: Capabilities | null;
}

export interface DevicesReport {
  /** Whether Raycast holds macOS Input Monitoring; `false` explains an empty list. */
  input_monitoring_granted: boolean;
  devices: Device[];
}

export interface DpiSetting {
  current: number;
  /** Every value the sensor accepts, ascending. */
  values: number[];
}

export interface WheelSetting {
  mode: "ratchet" | "free";
  /** Whether a fast flick releases the ratchet into free-spin. */
  smartshift: boolean;
  /** Release speed in quarter turns per second; `null` while SmartShift is off. */
  threshold: number | null;
}

export interface BacklightSetting {
  enabled: boolean;
  automatic: boolean;
  level: number;
  levels: number;
  /** What may change beyond on/off. */
  controls: ("automatic" | "level")[];
}

/** A device's live settings; `null` where the device lacks the feature. */
export interface SettingsReport {
  dpi: DpiSetting | null;
  wheel: WheelSetting | null;
  scroll: { inverted: boolean } | null;
  fn_lock: boolean | null;
  backlight: BacklightSetting | null;
  /** Settings the device has but did not answer for. */
  unreadable: string[];
}

export type Switch = "on" | "off";

export interface PermissionReport {
  input_monitoring_granted: boolean;
}

interface Envelope<T> {
  schema_version: number;
  ok: boolean;
  data?: T;
  error?: { code: string; message: string };
}

/** A failure reported by `raylogi`, or a failure to run it at all. */
export class RaylogiError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "RaylogiError";
  }
}

const cache = new Cache();
const DEVICES_KEY = "devices";

/** List every Logitech device this Mac reaches, and remember the answer. */
export async function listDevices(): Promise<DevicesReport> {
  const report = await run<DevicesReport>(["devices"]);
  cache.set(DEVICES_KEY, JSON.stringify(report));
  return report;
}

/** The last device list any command read, without touching the devices. */
export function cachedDevices(): DevicesReport | undefined {
  const raw = cache.get(DEVICES_KEY);
  return raw ? (JSON.parse(raw) as DevicesReport) : undefined;
}

/** A directly connected device and the OS node that carries it now. */
export interface Presence {
  device: string;
  /** Changes whenever the device disconnects and connects again. */
  node: string;
}

/** The Bluetooth and wired devices connected now; wakes no device. */
export function listPresence(): Promise<Presence[]> {
  return run(["presence"]);
}

/** Mouse settings the user chose, to put back after the mouse powers off. */
export interface KeptSettings {
  dpi?: number;
  mode?: WheelSetting["mode"];
  smartshift?: boolean;
  threshold?: number;
  scrollInverted?: boolean;
}

/** Write `kept` back to `device` in one pass. */
export function restoreSettings(device: string, kept: KeptSettings): Promise<unknown> {
  const args = ["restore", "--device", device];
  if (kept.dpi !== undefined) args.push("--dpi", String(kept.dpi));
  if (kept.mode) args.push("--mode", kept.mode);
  if (kept.smartshift !== undefined) args.push("--smartshift", kept.smartshift ? "on" : "off");
  if (kept.threshold !== undefined) args.push("--threshold", String(kept.threshold));
  if (kept.scrollInverted !== undefined) args.push("--scroll-inverted", kept.scrollInverted ? "on" : "off");
  return run(args);
}

/** Development diagnostic: backlight read times on a held channel vs fresh opens. */
export function measureLatency(device: string): Promise<{ held_ms: number[]; fresh_ms: number[] }> {
  return run(["latency", "--device", device]);
}

/** Read every setting `device` offers, and remember the answer. */
export async function readSettings(device: string): Promise<SettingsReport> {
  const report = await run<SettingsReport>(["settings", "--device", device]);
  cache.set(settingsKey(device), JSON.stringify(report));
  return report;
}

/** The last settings read for `device`, without touching it. */
export function cachedSettings(device: string): SettingsReport | undefined {
  const raw = cache.get(settingsKey(device));
  return raw ? (JSON.parse(raw) as SettingsReport) : undefined;
}

/** Remember settings the screen now shows after a change. */
export function rememberSettings(device: string, settings: SettingsReport) {
  cache.set(settingsKey(device), JSON.stringify(settings));
}

/** The mouse settings remembered for `device`, if any. */
export function keptSettings(device: string): KeptSettings | undefined {
  const raw = cache.get(keptKey(device));
  return raw ? (JSON.parse(raw) as KeptSettings) : undefined;
}

/** Remember `change` on top of what `device` already keeps. */
export function keepSettings(device: string, change: KeptSettings) {
  cache.set(keptKey(device), JSON.stringify({ ...keptSettings(device), ...change }));
}

function keptKey(device: string): string {
  return `kept:${device}`;
}

function settingsKey(device: string): string {
  return `settings:${device}`;
}

/** Set the DPI; the device uses the nearest value it supports. */
export function setDpi(device: string, dpi: number): Promise<{ dpi: number }> {
  return run(["dpi", "--device", device, "--set", String(dpi)]);
}

export function setWheel(
  device: string,
  change: { mode?: WheelSetting["mode"]; smartshift?: Switch; threshold?: number },
): Promise<WheelSetting> {
  const args = ["wheel", "--device", device];
  if (change.mode) args.push("--mode", change.mode);
  if (change.smartshift) args.push("--smartshift", change.smartshift);
  if (change.threshold !== undefined) args.push("--threshold", String(change.threshold));
  return run(args);
}

export function setScrollInverted(device: string, inverted: Switch): Promise<{ inverted: boolean }> {
  return run(["scroll", "--device", device, "--inverted", inverted]);
}

export function setFnLock(device: string, on: Switch): Promise<{ fn_lock: boolean }> {
  return run(["fn-lock", "--device", device, "--set", on]);
}

export type BacklightChange = { toggle: true } | { set: Switch } | { level: number } | { automatic: Switch };

export function setBacklight(device: string, change: BacklightChange): Promise<BacklightSetting> {
  const args = ["backlight", "--device", device];
  if ("toggle" in change) args.push("--toggle");
  else if ("set" in change) args.push("--set", change.set);
  else if ("level" in change) args.push("--level", String(change.level));
  else args.push("--automatic", change.automatic);
  return run(args);
}

/** Ask macOS for Input Monitoring on Raycast's behalf, then report the grant. */
export function requestInputMonitoring(): Promise<PermissionReport> {
  return run<PermissionReport>(["permission", "--request"]);
}

function binaryPath(): string {
  const { binaryPath: override } = getPreferenceValues<Preferences>();
  const path = override?.trim() || join(environment.assetsPath, "raylogi");
  try {
    accessSync(path, constants.X_OK);
  } catch {
    try {
      // Raycast copies assets without their executable bit.
      chmodSync(path, 0o755);
    } catch {
      throw new RaylogiError("binary_missing", `raylogi was not found at ${path}. Run "npm run binary" first.`);
    }
  }
  return path;
}

/** Reads in flight, by arguments: an identical read joins the running one. */
const readsInFlight = new Map<string, Promise<unknown>>();

/**
 * The last queued run. raylogi runs one at a time: two processes talking to
 * one Bluetooth device receive each other's replies and slow each other down.
 */
let queue: Promise<unknown> = Promise.resolve();

function run<T>(args: string[]): Promise<T> {
  const isRead = args[0] === "devices" || args[0] === "settings";
  const key = args.join("\u0000");
  if (isRead) {
    const running = readsInFlight.get(key);
    if (running) return running as Promise<T>;
  }
  const result = queue.then(
    () => spawn<T>(args),
    () => spawn<T>(args),
  );
  queue = result.catch(() => undefined);
  if (isRead) {
    readsInFlight.set(key, result);
    result.then(
      () => readsInFlight.delete(key),
      () => readsInFlight.delete(key),
    );
  }
  return result;
}

function spawn<T>(args: string[]): Promise<T> {
  let path: string;
  try {
    path = binaryPath();
  } catch (error) {
    return Promise.reject(error);
  }
  const started = Date.now();
  // In development, raylogi traces every HID++ request to stderr, timestamped,
  // and the extension logs it with the run's wall time to `npm run dev`.
  const env = environment.isDevelopment ? { ...process.env, OPENLOGI_LOG: DEV_LOG_FILTER } : process.env;
  return new Promise((resolve, reject) => {
    // `raylogi` exits non-zero on a reported failure but still prints its
    // envelope, so stdout is parsed whatever the exit status.
    execFile(path, args, { timeout: TIMEOUT_MS, env, maxBuffer: 16 * 1024 * 1024 }, (error, stdout, stderr) => {
      if (environment.isDevelopment) {
        console.log(`[raylogi] ${args.join(" ")} took ${Date.now() - started} ms\n${stdout}\n${stderr}`);
      }
      try {
        resolve(parseEnvelope<T>(stdout));
      } catch (parseError) {
        reject(error && !stdout.trim() ? new RaylogiError("spawn_failed", error.message) : parseError);
      }
    });
  });
}

function parseEnvelope<T>(stdout: string): T {
  let envelope: Envelope<T>;
  try {
    envelope = JSON.parse(stdout) as Envelope<T>;
  } catch {
    throw new RaylogiError("invalid_output", "raylogi printed something that is not JSON.");
  }
  if (envelope.schema_version !== SCHEMA_VERSION) {
    throw new RaylogiError(
      "schema_mismatch",
      `raylogi speaks schema ${envelope.schema_version}, this extension expects ${SCHEMA_VERSION}. Rebuild the binary.`,
    );
  }
  if (!envelope.ok || envelope.data === undefined) {
    throw new RaylogiError(envelope.error?.code ?? "unknown", envelope.error?.message ?? "raylogi failed.");
  }
  return envelope.data;
}
