import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  closeCompanionPairing,
  forgetCompanionPhone,
  grantCompanion,
  listCompanionItems,
  listCompanions,
  openCompanionPairing,
  removeCompanionItem,
  revokeCompanion,
  sendFileToCompanion,
  sendTextToCompanion,
  setCompanionStepUpPolicy,
  turnOffCompanionPush,
  type CompanionPairing,
  type CompanionPhone,
  type CompanionSharedItem,
  type Companions,
  type CompanionStepUpPolicy,
  type WaitingCompanion,
} from "../../lib/tauri";
import { formatBytes } from "../../lib/format";
import { Badge, Dialog, Icon, ListRow, Notice, errorText } from "./ui";

/** How often the section asks again while it is open: a phone pairing or
 * asking to be added shows up without a click. */
const REFRESH_MS = 2000;

const DEFAULT_POLICY: CompanionStepUpPolicy = { share: false, decide: false, act: false, direct: true };

const POLICY_ROWS: ReadonlyArray<{ key: keyof CompanionStepUpPolicy; label: string; detail: string }> = [
  { key: "direct", label: "Accepting requests from other devices", detail: "Letting another device run an Agent here, or a folder move. Recommended." },
  { key: "decide", label: "Answering an Agent", detail: "Approving or denying what Codex or Claude Code asks during a run." },
  { key: "act", label: "Starting and stopping runs", detail: "New turns, continuing sessions, Stop, Retry." },
  { key: "share", label: "Sending files and clipboard", detail: "To or from this computer." },
];

const LAPSE_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: "", label: "Keep allowing it" },
  { value: "7", label: "Stop after 7 days" },
  { value: "30", label: "Stop after 30 days" },
  { value: "90", label: "Stop after 90 days" },
];

function dateLabel(seconds: number): string {
  return new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

function minutesLeft(expiresAt: number): string {
  const minutes = Math.max(1, Math.ceil((expiresAt * 1000 - Date.now()) / 60000));
  return minutes === 1 ? "about a minute" : `${minutes} minutes`;
}

export function faceIdSummary(policy: CompanionStepUpPolicy): string {
  const asked = POLICY_ROWS.filter((row) => policy[row.key]).map((row) => row.label.toLowerCase());
  return asked.length ? `Face ID for ${asked.join(", ")}` : "No Face ID beyond signing in";
}

/** Settings → Devices & trust → Companions: phones that let this
 * computer's user see their work here and act as them, within a fixed list.
 * Pairing lets a phone connect; only adding it here, after consent, lets it
 * do anything. */
export function CompanionsSettings() {
  const [state, setState] = useState<Companions | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState<WaitingCompanion | null>(null);
  const [choosing, setChoosing] = useState<CompanionPhone | null>(null);
  const [revoking, setRevoking] = useState<CompanionPhone | null>(null);
  const [forgetting, setForgetting] = useState<CompanionPhone | null>(null);
  const [sending, setSending] = useState<CompanionPhone | null>(null);

  const refresh = useCallback(async () => {
    setState(await listCompanions().catch(() => null));
  }, []);
  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  async function act(action: () => Promise<Companions>, fallback: string): Promise<boolean> {
    setPending(true); setError(null);
    try { setState(await action()); return true; }
    catch (nextError) { setError(errorText(nextError, fallback)); return false; }
    finally { setPending(false); }
  }

  const phones = state?.phones ?? [];
  const waiting = state?.waiting ?? [];
  // Shown only where this build offers Companions.
  if (!state?.available) return null;
  return <section className="section" aria-label="Companions">
    <div className="section-head"><h2>Companions</h2><p>Your phone with Maris on it can see your work on this computer and act as you, within a fixed list of actions, while you are signed in to the app on it. Pairing lets it connect; nothing is allowed until you add it here.</p></div>

    {waiting.map((phone) => <Notice key={phone.enrollmentId} tone="info" title={`${phone.label} asks to be your Companion`} action={<button type="button" className="btn btn-sm" disabled={pending} onClick={() => setAdding(phone)}>Review…</button>}>
      Compare the fingerprint on the phone before you add it.
    </Notice>)}

    {state?.pairing ? <PairingCard pairing={state.pairing} pending={pending} onClose={() => void act(closeCompanionPairing, "Maris could not stop showing the code.")} /> : null}

    <div className="card"><div className="list">
      {phones.length === 0 ? <p className="list-empty">No phone yet.</p> : phones.map((phone) => <ListRow
        key={phone.phoneHostRef}
        leading={<Icon name="device" />}
        title={<>{phone.deviceName}{" "}{phone.signedIn ? <Badge tone="ok">Signed in</Badge> : phone.connected ? <Badge tone="live">Connected</Badge> : null}{phone.companion?.lapsed ? <> <Badge tone="warn">Lapsed</Badge></> : null}</>}
        meta={phone.companion
          ? `Companion since ${dateLabel(phone.companion.grantedAt)} · ${phone.companion.lastUsedAt ? `last used ${dateLabel(phone.companion.lastUsedAt)}` : "not used yet"} · ${faceIdSummary(phone.companion.stepUpPolicy)} · ${phone.pushRelay ? `notifications through ${phone.pushRelay}` : "no notifications"}`
          : `Paired ${dateLabel(phone.pairedAt)} · ${waiting.some((asking) => asking.phoneHostRef === phone.phoneHostRef) ? "asks to be your Companion" : "not a Companion: open Maris on it to ask"}`}
        side={<span className="row">
          {phone.companion ? <button type="button" className="btn btn-sm" disabled={pending} onClick={() => setSending(phone)}>Send…</button> : null}
          {phone.companion ? <button type="button" className="btn btn-sm" disabled={pending} onClick={() => setChoosing(phone)}>Face ID…</button> : null}
          {phone.companion && phone.pushRelay ? <button type="button" className="btn btn-sm" disabled={pending} title="The phone can turn them on again" onClick={() => void act(() => turnOffCompanionPush(phone.companion!.grantId), "Maris could not turn notifications off.")}>Turn off notifications</button> : null}
          {phone.companion ? <button type="button" className="btn btn-danger btn-sm" disabled={pending} onClick={() => setRevoking(phone)}>Revoke…</button> : null}
          <button type="button" className="btn btn-danger btn-sm" disabled={pending} onClick={() => setForgetting(phone)}>Forget…</button>
        </span>}
      />)}
    </div></div>
    {state && !state.pairing ? <div><button type="button" className="btn btn-sm" disabled={pending} onClick={() => void act(openCompanionPairing, "Maris could not show a pairing code.")}><Icon name="plus" small />Pair a phone…</button></div> : null}
    {error ? <p className="error-text" role="alert">{error}</p> : null}

    {adding ? <AddCompanionDialog phone={adding} pending={pending} onClose={() => setAdding(null)} onAdd={(policy, lapseDays) => void act(() => grantCompanion({ enrollmentId: adding.enrollmentId, expectedFingerprint: adding.fingerprint, stepUpPolicy: policy, lapseDays, understood: true }), "Maris could not add the phone.").then((ok) => { if (ok) setAdding(null); })} /> : null}
    {choosing?.companion ? <FaceIdDialog phone={choosing} policy={choosing.companion.stepUpPolicy} pending={pending} onClose={() => setChoosing(null)} onSave={(policy) => void act(() => setCompanionStepUpPolicy(choosing.companion!.grantId, policy), "Maris could not change it.").then((ok) => { if (ok) setChoosing(null); })} /> : null}
    {revoking?.companion ? <Dialog title={`Revoke ${revoking.deviceName}?`} onClose={() => { if (!pending) setRevoking(null); }} footer={<><button type="button" className="btn" disabled={pending} onClick={() => setRevoking(null)}>Cancel</button><button type="button" className="btn btn-danger-solid" disabled={pending} onClick={() => void act(() => revokeCompanion(revoking.companion!.grantId), "Maris could not revoke it.").then(() => setRevoking(null))}>Revoke</button></>}>
      <p>From now on {revoking.deviceName} cannot see or do anything on this computer, and Maris on it is signed out here now. It stays paired: to add it again, open Maris on it and add it here.</p>
      <p className="small muted">Runs it started keep running: they are yours. Stop them here if you want them to end.</p>
    </Dialog> : null}
    {sending ? <SendToPhoneDialog phone={sending} onClose={() => setSending(null)} /> : null}
    {forgetting ? <Dialog title={`Forget ${forgetting.deviceName}?`} onClose={() => { if (!pending) setForgetting(null); }} footer={<><button type="button" className="btn" disabled={pending} onClick={() => setForgetting(null)}>Cancel</button><button type="button" className="btn btn-danger-solid" disabled={pending} onClick={() => void act(() => forgetCompanionPhone(forgetting.phoneHostRef), "Maris could not forget the phone.").then(() => setForgetting(null))}>Forget phone</button></>}>
      <p>It can no longer connect to this computer{forgetting.companion ? ", and it is no longer your Companion here" : ""}. To use it again, pair it with a new code.</p>
    </Dialog> : null}
  </section>;
}

function PairingCard({ pairing, pending, onClose }: { pairing: CompanionPairing; pending: boolean; onClose: () => void }) {
  const [copied, setCopied] = useState(false);
  return <div className="card companion-pairing">
    <div className="companion-qr" role="img" aria-label="QR code to scan with Maris on your phone" dangerouslySetInnerHTML={{ __html: pairing.qrSvg }} />
    <div className="companion-pairing-steps">
      <strong>Pair your phone</strong>
      <p className="small">Open Maris on the phone and scan this code. It pairs the phone; you add it as a Companion next.</p>
      <p className="xsmall subtle">Works for one phone, for {minutesLeft(pairing.expiresAt)}. Show it only to the phone you mean: the code pairs whoever scans it first.</p>
      <p className="xsmall subtle">Pasting the ticket instead? Type this code on the phone too:</p>
      <p className="companion-code mono" aria-label={`Pairing code ${pairing.code.split("").join(" ")}`}>{pairing.code.slice(0, 4)} {pairing.code.slice(4)}</p>
      <div className="row">
        <button type="button" className="btn btn-sm" onClick={() => { void navigator.clipboard.writeText(pairing.ticket).then(() => setCopied(true)); }}><Icon name="copy" small />{copied ? "Copied" : "Copy ticket"}</button>
        <button type="button" className="btn btn-ghost btn-sm" disabled={pending} onClick={onClose}>Stop showing</button>
      </div>
    </div>
  </div>;
}

function PolicyChecks({ policy, disabled, onChange }: { policy: CompanionStepUpPolicy; disabled: boolean; onChange: (policy: CompanionStepUpPolicy) => void }) {
  return <>{POLICY_ROWS.map((row) => <label key={row.key} className="check"><input type="checkbox" checked={policy[row.key]} disabled={disabled} onChange={(event) => onChange({ ...policy, [row.key]: event.target.checked })} /><span>{row.label}<small>{row.detail}</small></span></label>)}</>;
}

/** The informed-consent step: what a Companion may do, the fingerprint to
 * compare, and which actions ask for Face ID. */
export function AddCompanionDialog({ phone, pending, onClose, onAdd }: { phone: WaitingCompanion; pending: boolean; onClose: () => void; onAdd: (policy: CompanionStepUpPolicy, lapseDays: number | null) => void }) {
  const [matches, setMatches] = useState(false);
  const [understood, setUnderstood] = useState(false);
  const [policy, setPolicy] = useState<CompanionStepUpPolicy>(DEFAULT_POLICY);
  const [lapse, setLapse] = useState("");
  return <Dialog
    title={`Make ${phone.label} your Companion?`}
    labelledBy="companion-consent-title"
    wide
    onClose={() => { if (!pending) onClose(); }}
    footer={<><button type="button" className="btn" disabled={pending} onClick={onClose}>Cancel</button><button type="button" className="btn btn-primary" disabled={pending || !matches || !understood} onClick={() => onAdd(policy, lapse ? Number(lapse) : null)}>{pending ? "Adding…" : "Add Companion"}</button></>}
  >
    <p>This phone may see your work on this computer and act as you, within the listed actions, while you are signed in to Maris on it.</p>
    <p className="small"><strong>It can:</strong></p>
    <ul className="small consent-list">
      <li>See what you see here: conversations, runs and their activity, sessions, and what waits for you.</li>
      <li>Answer what waits for you: an Agent's question, or another device's request to run something here.</li>
      <li>Start, continue and stop runs in your folders, and send files and clipboard both ways.</li>
    </ul>
    <p className="small"><strong>It cannot:</strong> type a path, open a terminal, change settings, give Full Access, or do anything while you are signed out of Maris on it.</p>
    <p className="small"><strong>It ends</strong> when you Revoke or Forget it here, or when the phone is paired again with a new key.</p>

    <div className="companion-fingerprint">
      <span className="small">The phone shows this fingerprint:</span>
      <span className="mono">{phone.fingerprint}</span>
    </div>
    <label className="check"><input type="checkbox" checked={matches} disabled={pending} onChange={(event) => setMatches(event.target.checked)} /><span>It matches what {phone.label} shows</span></label>

    <p className="small"><strong>Ask for Face ID on the phone before:</strong></p>
    <PolicyChecks policy={policy} disabled={pending} onChange={setPolicy} />
    <label className="small companion-lapse">If it goes unused
      <select value={lapse} disabled={pending} onChange={(event) => setLapse(event.target.value)}>{LAPSE_OPTIONS.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}</select>
    </label>

    <label className="check"><input type="checkbox" checked={understood} disabled={pending} onChange={(event) => setUnderstood(event.target.checked)} /><span>I understand that {phone.label} can act as me on this computer while I am signed in to Maris on it.</span></label>
  </Dialog>;
}

function FaceIdDialog({ phone, policy: current, pending, onClose, onSave }: { phone: CompanionPhone; policy: CompanionStepUpPolicy; pending: boolean; onClose: () => void; onSave: (policy: CompanionStepUpPolicy) => void }) {
  const [policy, setPolicy] = useState(current);
  return <Dialog
    title={`Face ID on ${phone.deviceName}`}
    description="Signing in to Maris on the phone always needs Face ID. These ask again, for the one action, before it runs."
    onClose={() => { if (!pending) onClose(); }}
    footer={<><button type="button" className="btn" disabled={pending} onClick={onClose}>Cancel</button><button type="button" className="btn btn-primary" disabled={pending} onClick={() => onSave(policy)}>Save</button></>}
  >
    <PolicyChecks policy={policy} disabled={pending} onChange={setPolicy} />
  </Dialog>;
}

/** "Send to <phone>": text or a file waits here until the phone fetches it,
 * the next time Maris is open on it. Nothing is pushed into the phone. */
function SendToPhoneDialog({ phone, onClose }: { phone: CompanionPhone; onClose: () => void }) {
  const [text, setText] = useState("");
  const [held, setHeld] = useState<CompanionSharedItem[]>([]);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    const items = await listCompanionItems().catch(() => null);
    if (items) setHeld(items.filter((item) => item.direction === "to_phone" && item.phoneHostRef === phone.phoneHostRef));
  }, [phone.phoneHostRef]);
  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  async function run(action: () => Promise<unknown>, fallback: string): Promise<boolean> {
    setPending(true); setError(null);
    try { await action(); await refresh(); return true; }
    catch (nextError) { setError(errorText(nextError, fallback)); return false; }
    finally { setPending(false); }
  }

  async function chooseFile() {
    const chosen = await open({ multiple: false, directory: false });
    if (typeof chosen === "string") await run(() => sendFileToCompanion(phone.phoneHostRef, chosen), "Maris could not keep the file for the phone.");
  }

  return <Dialog title={`Send to ${phone.deviceName}`} onClose={() => { if (!pending) onClose(); }} footer={<button type="button" className="btn" disabled={pending} onClick={onClose}>Done</button>}>
    <p className="small muted">It waits on this computer until Maris on {phone.deviceName} fetches it. Up to 256 MB a file.</p>
    <textarea className="input" rows={3} value={text} placeholder="Text or a link" aria-label={`Text for ${phone.deviceName}`} onChange={(event) => setText(event.target.value)} />
    <div className="row">
      <button type="button" className="btn btn-sm btn-primary" disabled={pending || !text.trim()} onClick={() => void run(() => sendTextToCompanion(phone.phoneHostRef, text), "Maris could not keep the text for the phone.").then((ok) => { if (ok) setText(""); })}>Send text</button>
      <button type="button" className="btn btn-sm" disabled={pending} onClick={() => void chooseFile()}><Icon name="file" small />Choose file…</button>
    </div>
    {error ? <p className="error-text" role="alert">{error}</p> : null}
    {held.length ? <div className="list">
      {held.map((item) => <ListRow
        key={item.itemId}
        leading={<Icon name={item.kind === "text" ? "copy" : "file"} />}
        title={item.kind === "text" ? (item.text ?? "Text") : (item.name ?? "File")}
        meta={`${item.kind === "file" ? `${formatBytes(item.size)} · ` : ""}${item.fetchedAt ? `opened on the phone ${dateLabel(item.fetchedAt)}` : "waiting for the phone"}`}
        side={<button type="button" className="btn btn-ghost btn-sm" disabled={pending} onClick={() => void run(() => removeCompanionItem(item.itemId), "Maris could not remove it.")}>Remove</button>}
      />)}
    </div> : null}
  </Dialog>;
}

