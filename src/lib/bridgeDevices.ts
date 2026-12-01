import type { BridgeFullAccess, FullAccessGrant } from "./tauri";
import type { PairedDeviceInfo, RoomInfo } from "./types";

/** The devices a Bridge is paired with. */
export function pairedDevices(room: RoomInfo): PairedDeviceInfo[] {
  return room.paired_devices ?? [];
}

/** Bridge details list the paired devices when there is more than one, or
 * when another can be added. A Bridge with one device and nothing to add
 * looks as it always did. */
export function showsDeviceList(room: RoomInfo): boolean {
  return pairedDevices(room).length > 1 || room.adds_devices === true;
}

export function deviceConnectionLabel(device: PairedDeviceInfo): string {
  return device.connected ? "Connected" : "Not connected";
}

/** What the open code does, for the user who shows it. */
export function openCodeCopy(room: RoomInfo, code: string): string {
  return room.add_device_code_display
    ? `Enter ${code} on the new device: under New Bridge if it does not have this Bridge yet, or under Add a device in this Bridge's details if it does. It is paired beside the devices already here, which keep their device-specific access. The new device starts without access. The code works once and expires after 15 minutes.`
    : `Enter ${code} on the other device: under New Bridge, or, if it already has this Bridge, in this panel there. The code works once and expires after 15 minutes.`;
}

/** One paired device's row in Full Access. */
export interface FullAccessDeviceRow {
  peerHostRef: string;
  label: string;
  displayFingerprint: string;
  grant: FullAccessGrant | null;
}

/** Full Access per paired device, named as Bridge details name them. Empty
 * unless the Bridge is paired with more than one device: with one, the
 * section keeps its single-device form. */
export function fullAccessDeviceRows(state: BridgeFullAccess | null, room: RoomInfo): FullAccessDeviceRow[] {
  const devices = state?.devices ?? [];
  if (devices.length < 2) return [];
  return devices.map((device) => ({
    peerHostRef: device.peerHostRef,
    label: pairedDevices(room).find((paired) => paired.hostRef === device.peerHostRef)?.label ?? device.grant?.deviceLabel ?? "Paired device",
    displayFingerprint: device.displayFingerprint,
    grant: device.grant,
  }));
}
