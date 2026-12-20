/**
 * The bridge to the bundled `raylogi` binary.
 *
 * Every call spawns `raylogi` once, reads the single JSON envelope it prints,
 * and returns its payload. The types below mirror `crates/raylogi/src/report.rs`;
 * keep them in step with `SCHEMA_VERSION` there.
 */

import { environment, getPreferenceValues } from "@raycast/api";
import { execFile } from "node:child_process";
import { accessSync, chmodSync, constants } from "node:fs";
import { join } from "node:path";

/** The envelope version this extension understands. */
const SCHEMA_VERSION = 1;

/** How long one `raylogi` run may take before it is abandoned. */
const TIMEOUT_MS = 20_000;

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

/** List every Logitech device this Mac reaches. */
export function listDevices(): Promise<DevicesReport> {
  return run<DevicesReport>(["devices"]);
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

function run<T>(args: string[]): Promise<T> {
  let path: string;
  try {
    path = binaryPath();
  } catch (error) {
    return Promise.reject(error);
  }
  return new Promise((resolve, reject) => {
    // `raylogi` exits non-zero on a reported failure but still prints its
    // envelope, so stdout is parsed whatever the exit status.
    execFile(path, args, { timeout: TIMEOUT_MS }, (error, stdout) => {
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
