import { useEffect, useState } from "react";
import { bridgeReachability, peerAddressProblem } from "../../lib/bridgeAddress";
import { bridgeInternetLine } from "../../lib/internetStatus";
import { addBridgeDevice, addKnownDeviceToBridge, getBridgeInternetStatus, listNearbyDevices, openInternetPairing, getBridgePeerAddress, openBridgeDevicePairing, openBridgePairing, presentDeviceIdentity, repairBridge, setBridgePeerAddress, type BridgeInternetStatus } from "../../lib/tauri";
import { deviceConnectionLabel, openCodeCopy, pairedDevices, showsDeviceList } from "../../lib/bridgeDevices";
import { bridgeCode, roomPeers } from "./workspaceViewModel";
import type { NearbyDevice, RoomInfo } from "../../lib/types";
import { Badge, Dot, Field, Icon, ListRow, Notice, errorText, type Tone } from "./ui";

const REACHABILITY_COPY = {
  connected: "Connected",
  reconnecting: "Reconnecting…",
  disconnected: "Not reachable. Maris keeps trying.",
  none: "No other device yet",
} as const;

/** One short status for the Bridge header and sidebar. */
export function bridgeStatus(room: RoomInfo): { label: string; tone: Tone } {
  const pairing = room.pairing_state ?? "pairing_required";
  const reachability = bridgeReachability(room);
  if (pairing === "pairing_required") return { label: "Pairing required", tone: "warn" };
  if (pairing === "awaiting_peer") return { label: "Waiting for device", tone: "neutral" };
  return {
    label: reachability === "disconnected" ? "Not reachable" : REACHABILITY_COPY[reachability],
    tone: reachability === "connected" ? "ok" : reachability === "reconnecting" ? "warn" : "neutral",
  };
}

/** Pairing and reachability for this Bridge. The remote address only says
 * where to look: the Bridge's own identity and session keys still decide
 * every connection. */
export function BridgeConnectionSection({ room, onPairingChanged }: { room: RoomInfo; onPairingChanged: () => Promise<void> }) {
  const [saved, setSaved] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ text: string; ok: boolean } | null>(null);
  const reachability = bridgeReachability(room);
  const pairing = room.pairing_state ?? "pairing_required";
  const [pairCode, setPairCode] = useState("");
  const [internet, setInternet] = useState<BridgeInternetStatus | null>(null);
  const [addressDevice, setAddressDevice] = useState("");
  const devices = pairedDevices(room);
  const peerHostRef = devices.find((device) => device.hostRef === addressDevice)?.hostRef ?? devices[0]?.hostRef;

  // The path can change at any time (a network change, the relay taking
  // over): asked again every few seconds while this panel is open.
  useEffect(() => {
    let cancelled = false;
    const refresh = () => void getBridgeInternetStatus(room.id).then((status) => { if (!cancelled) setInternet(status); }).catch(() => undefined);
    refresh();
    const timer = window.setInterval(refresh, 5_000);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, [room.id]);

  async function act(action: () => Promise<string>, failure: string) {
    setBusy(true); setMessage(null);
    try { setMessage({ text: await action(), ok: true }); }
    catch (error) { setMessage({ text: errorText(error, failure), ok: false }); }
    finally { setBusy(false); }
  }

  const pairWithCode = () => act(async () => {
    await repairBridge(room.id, pairCode);
    setPairCode("");
    await onPairingChanged();
    return "Paired with the device that showed this code.";
  }, "Maris could not pair with that code.");

  // An internet pairing ticket for the open code, shown until it closes.
  const [ticket, setTicket] = useState<string | null>(null);
  useEffect(() => { if (pairing !== "awaiting_peer") setTicket(null); }, [pairing]);
  const pairAcrossInternet = () => act(async () => {
    setTicket(await openInternetPairing(room.id));
    return "Send the ticket and the code to your other device. Both need Connect across the internet on.";
  }, "Maris could not open internet pairing.");

  const showNewCode = () => act(async () => {
    await openBridgePairing(room.id);
    await onPairingChanged();
    return "Shown. On the other device, open New Bridge and enter the new code.";
  }, "Maris could not create a new code.");

  useEffect(() => {
    let cancelled = false;
    setSaved(null); setDraft(""); setMessage(null);
    void getBridgePeerAddress(room.id, peerHostRef).then((address) => {
      if (!cancelled) { setSaved(address); setDraft(address ?? ""); }
    }).catch(() => undefined);
    return () => { cancelled = true; };
  }, [room.id, peerHostRef]);

  function save(address: string | null) {
    if (address !== null) {
      const problem = peerAddressProblem(address);
      if (problem) { setMessage({ text: problem, ok: false }); return; }
    }
    void act(async () => {
      const stored = await setBridgePeerAddress(room.id, address === null ? null : address.trim(), peerHostRef);
      setSaved(stored);
      setDraft(stored ?? "");
      return stored ? "Saved. Maris will also look for this device at this address." : "Private-network address removed.";
    }, "Maris could not save this address.");
  }

  const statusLabel = pairing === "pairing_required" ? "Pairing required" : REACHABILITY_COPY[reachability];
  return <>
    <section className="inspector-section" aria-label="Connection">
      <h3>Connection</h3>
      <div className="row"><Dot tone={reachability === "connected" ? "ok" : reachability === "reconnecting" ? "warn" : "neutral"} /><span className="spacer small">{statusLabel}</span><Badge>{pairing === "paired" ? "Paired" : pairing === "awaiting_peer" ? "Code open" : "Not paired"}</Badge></div>
      <p className="small muted">{pairing === "paired"
        ? room.adds_devices
          ? "This Bridge reconnects only to the devices it was paired with, each proving its identity each time. Pairing again replaces them all and starts fresh: folders shared with this Bridge and Agent tasks and conversations from before are removed. Adding a device keeps them."
          : "This Bridge reconnects only to the device it was paired with, which proves its identity each time. Pairing a different device starts fresh: folders shared with this Bridge and Agent tasks and conversations from before are removed."
        : pairing === "awaiting_peer"
          ? openCodeCopy(room, room.add_device_code_display ?? bridgeCode(room))
          : "This Bridge has no verified device, so it cannot reconnect or receive anything. Pair it again: show a new code here and enter it in this panel on the other device, or enter the code the other device shows. Only the code decides which device is trusted; give it only to your own device. Folders shared with this Bridge and earlier Agent tasks and conversations are removed when it pairs."}</p>
      {pairing === "awaiting_peer" ? ticket ? <div className="stack">
        <Field label="Pairing ticket" hint="Not secret: it only says how to reach this device across the internet. On the other device, choose New Bridge › Join with a code › “on another network”, paste it, and type the code. It stops working when the code does.">
          <div className="row">
            <input className="input input-mono" readOnly value={ticket} aria-label="Pairing ticket" onFocus={(event) => event.currentTarget.select()} />
            <button type="button" className="btn btn-sm" onClick={() => void navigator.clipboard?.writeText(ticket)}>Copy</button>
          </div>
        </Field>
      </div> : <div><button type="button" className="btn btn-sm" disabled={busy} title="For a device with no network in common with this one: no LAN, Tailscale or WireGuard needed" onClick={() => void pairAcrossInternet()}>Pair across the internet…</button></div> : null}
      {/* Shown in every state: after the other device replaces its identity
          this side still looks paired, and only this field can re-pair it.
          While paired it is one click away instead of always open. */}
      <details className="disclosure" open={pairing !== "paired"}>
        <summary><Icon name="chevron" small />{pairing !== "paired" ? "Pair this Bridge" : room.adds_devices ? "Pair again (replaces every paired device)" : "Pair again or replace the device"}</summary>
        <div className="disclosure-body stack">
          <Field label="Pair with a code" hint="The 8-digit code the other device shows.">
            <div className="row">
              <input className="input input-mono" value={pairCode} onChange={(event) => setPairCode(event.target.value.replace(/\D/g, "").slice(0, 8))} placeholder="4829 1736" aria-label="Code shown on the other device" disabled={busy} inputMode="numeric" />
              <button type="button" className="btn btn-primary" disabled={busy || pairCode.length !== 8} onClick={() => void pairWithCode()}>Pair</button>
            </div>
          </Field>
          <div><button type="button" className="btn btn-sm" disabled={busy} onClick={() => void showNewCode()}>{pairing !== "paired" ? "Show a new code" : room.adds_devices ? "Show a code that replaces them…" : "Show a code for a different device"}</button></div>
        </div>
      </details>
    </section>
    {showsDeviceList(room) ? <BridgeDevicesSection room={room} busy={busy} act={act} onPairingChanged={onPairingChanged} /> : null}

    <section className="inspector-section" aria-label="Another network">
      <h3>Reach a device on another network</h3>
      {devices.length > 1 ? <Field label="Device">
        <select className="input" aria-label="Device for private-network address" disabled={busy} value={peerHostRef} onChange={(event) => setAddressDevice(event.target.value)}>
          {devices.map((device) => <option key={device.hostRef} value={device.hostRef}>{device.label} · {device.displayFingerprint}</option>)}
        </select>
      </Field> : <p className="small muted"><strong>Across the internet:</strong> {bridgeInternetLine(internet)}</p>}
      <p className="small muted">{saved ? <>Maris also looks for it at <span className="mono">{saved}</span>.</> : "No private-network address."} An address gives the other device no permissions.</p>
      <details className="disclosure" open={!!saved}>
        <summary><Icon name="chevron" small />{saved ? "Change address" : "Add a private-network address"}</summary>
        <div className="disclosure-body stack">
          <p className="xsmall subtle">Its address on a private network you both use, such as Tailscale or WireGuard. Maris tries it first when reconnecting, then this network.</p>
          <input className="input input-mono" value={draft} onChange={(event) => setDraft(event.target.value)} placeholder="home-pc.tail1234.ts.net" aria-label="Remote address for this Bridge" disabled={busy} />
          <div className="row">
            {saved ? <button type="button" className="btn btn-sm" disabled={busy} onClick={() => save(null)}>Remove</button> : null}
            <button type="button" className="btn btn-sm" disabled={busy || !draft.trim() || draft.trim() === saved} onClick={() => save(draft)}>Save address</button>
          </div>
        </div>
      </details>
    </section>
    {message ? <Notice tone={message.ok ? "ok" : "bad"}>{message.text}</Notice> : null}
  </>;
}

/** The devices this Bridge is paired with, and, where it is available,
 * adding another beside them. Each device is paired by its own code (or as
 * a device paired before); one device never vouches for another. */
function BridgeDevicesSection({ room, busy, act, onPairingChanged }: {
  room: RoomInfo;
  busy: boolean;
  act: (action: () => Promise<string>, failure: string) => Promise<void>;
  onPairingChanged: () => Promise<void>;
}) {
  const [code, setCode] = useState("");
  const devices = pairedDevices(room);
  // Nearby devices paired with this one before and not on this Bridge yet:
  // added by signed invitation, with no code.
  const [known, setKnown] = useState<NearbyDevice[]>([]);
  const adds = Boolean(room.adds_devices);
  useEffect(() => {
    if (!adds) return;
    let current = true;
    listNearbyDevices().then((nearby) => {
      if (current) setKnown(nearby.filter((device) => device.known && device.compatible));
    }).catch(() => { if (current) setKnown([]); });
    return () => { current = false; };
  }, [adds, devices.length]);

  const addKnown = (device: NearbyDevice) => act(async () => {
    await addKnownDeviceToBridge(device.device_id, room.id);
    await onPairingChanged();
    return `${device.display_name} was invited. It joins by proving the key it paired with; the devices already here are unchanged.`;
  }, "Maris could not add that device.");

  const showAddCode = () => act(async () => {
    await openBridgeDevicePairing(room.id);
    await onPairingChanged();
    return "Code shown. Enter it on the new device.";
  }, "Maris could not create a code.");

  const addWithCode = () => act(async () => {
    await addBridgeDevice(room.id, code);
    setCode("");
    await onPairingChanged();
    return "Paired with that device too. The devices already paired here are unchanged.";
  }, "Maris could not pair with that code.");

  return <section className="inspector-section" aria-label="Devices on this Bridge">
    <h3>Devices on this Bridge</h3>
    {devices.length ? <div className="card"><div className="list">
      {devices.map((device) => <ListRow
        key={device.hostRef}
        leading={<Dot tone={device.connected ? "ok" : "neutral"} />}
        title={device.label}
        meta={<span className="mono">{device.displayFingerprint}</span>}
        side={<Badge tone={device.connected ? "ok" : "neutral"}>{deviceConnectionLabel(device)}</Badge>}
      />)}
    </div></div> : <p className="small muted">No device is paired with this Bridge yet.</p>}
    <p className="xsmall subtle">Each device is trusted because its own pairing code proved it. What one device may do here (its Agent tasks, shared folders, Full Access, terminals) is its own: another device of this Bridge can neither use nor end it.</p>
    {room.adds_devices ? <details className="disclosure" open={Boolean(room.add_device_code_display)}>
      <summary><Icon name="chevron" small />Add a device</summary>
      <div className="disclosure-body stack">
        <p className="small muted">Pair the new device with each device of this Bridge in turn: one shows a code, the other enters it. Paired devices keep their device-specific access. The new device starts without access. Bridge Plans run only on a Bridge paired with one device.</p>
        {room.add_device_code_display ? <div className="stack">
          <p className="mono fingerprint-callout" aria-label="Code for the new device">{room.add_device_code_display}</p>
          <p className="small muted">{openCodeCopy(room, "this code")}</p>
        </div> : null}
        {known.length ? <div className="row row-wrap" style={{ gap: 6 }} aria-label="Devices paired before">
          {known.map((device) => <button key={device.device_id} type="button" className="btn btn-sm" disabled={busy} title="Paired with this device before: added without a code" onClick={() => void addKnown(device)}><Icon name="plus" small />Add {device.display_name}</button>)}
        </div> : null}
        <div><button type="button" className="btn btn-sm" disabled={busy} onClick={() => void showAddCode()}>{room.add_device_code_display ? "Show a new code" : "Show a code for a new device"}</button></div>
        <Field label="Enter the code another device of this Bridge shows" hint="Its Add a device code. Use this on the new device, after it joined this Bridge with its first code.">
          <div className="row">
            <input className="input input-mono" value={code} onChange={(event) => setCode(event.target.value.replace(/\D/g, "").slice(0, 8))} placeholder="4829 1736" aria-label="Add a device code" disabled={busy} inputMode="numeric" />
            <button type="button" className="btn btn-primary" disabled={busy || code.length !== 8} onClick={() => void addWithCode()}>Pair</button>
          </div>
        </Field>
      </div>
    </details> : null}
  </section>;
}

/** Proves this device's identity to the other device for this session, so
 * its user can compare fingerprints and choose to trust it. */
export function ShowDeviceIdentity({ room }: { room: RoomInfo }) {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ text: string; ok: boolean } | null>(null);
  const peerHostRef = roomPeers(room).find((peer) => peer.hostRef)?.hostRef ?? null;

  async function showDevice() {
    if (!peerHostRef) return;
    setBusy(true); setMessage(null);
    try {
      await presentDeviceIdentity(room.id, peerHostRef);
      setMessage({ text: "Shown. On the other device, this Bridge's Workspaces can now trust this one.", ok: true });
    } catch (error) {
      setMessage({ text: error instanceof Error ? error.message : "Maris could not reach the other device.", ok: false });
    } finally { setBusy(false); }
  }

  return <section className="inspector-section" aria-label="Show this device">
    <h3>Let the other device trust this one</h3>
    <p className="small muted">While this Bridge is open, Maris shows this device's identity to the other device once per connection, so its user can compare fingerprints and choose to trust it. It grants nothing by itself. If the other device says it has not seen this one, show it again.</p>
    <div><button type="button" className="btn btn-sm" disabled={busy || !peerHostRef} onClick={() => void showDevice()}>Show this device again</button></div>
    {message ? <Notice tone={message.ok ? "ok" : "bad"}>{message.text}</Notice> : null}
  </section>;
}
