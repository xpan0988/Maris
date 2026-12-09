import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import {
  getNotificationSettings, setNotificationSettings, testNotification, type NotificationSettings,
  listCodexNetworkFolders, setCodexNetworkFolder,
  describeProfile, getExecutionDefault, listExecutionPresets, setExecutionDefault,
  type ExecutionDefault, type ExecutionProfile,
} from "../../lib/runs";
import { formatTimestamp } from "../../lib/format";
import { Dialog, errorText, Field, Notice } from "./ui";

/** What a profile passes to each Agent, as the user consents to it. */
function ProfileLines({ profile }: { profile: ExecutionProfile }) {
  return <div className="stack" style={{ gap: 6 }}>
    {(["claude_code", "codex"] as const).map((provider) => <div key={provider} className="stack" style={{ gap: 2 }}>
      <strong className="small">{provider === "claude_code" ? "Claude Code" : "Codex"}</strong>
      <ul className="xsmall" style={{ margin: 0, paddingLeft: 16 }}>{describeProfile(profile, provider).map((line) => <li key={line}>{line}</li>)}</ul>
    </div>)}
  </div>;
}

const BOUNDARY_NOTE = "The Agents enforce these settings themselves; Maris approves nothing. Their sandbox, network list and deny rules are the boundary. Auto mode and auto-review are a model's judgement, not a boundary. These turns use each Agent's account on this device.";

/** Picks a preset or edits one as JSON, and asks for explicit consent to
 * exactly what it passes. `onConfirm` receives a confirmed profile. */
function ProfileEditor({ initial, onChange }: {
  initial: ExecutionProfile | null;
  onChange: (profile: ExecutionProfile | null, problem: string | null) => void;
}) {
  const [presets, setPresets] = useState<ExecutionProfile[]>([]);
  const [text, setText] = useState(initial ? JSON.stringify(initial, null, 2) : "");
  useEffect(() => {
    void listExecutionPresets().then((list) => {
      setPresets(list);
      if (!initial) {
        const unattended = list.find((profile) => profile.name !== "Ask") ?? list[0];
        if (unattended) { setText(JSON.stringify(unattended, null, 2)); onChange(unattended, null); }
      }
    }).catch(() => undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const update = (next: string) => {
    setText(next);
    try { onChange(JSON.parse(next) as ExecutionProfile, null); } catch { onChange(null, "Not valid JSON."); }
  };
  return <div className="stack" style={{ gap: 8 }}>
    <div className="row row-wrap" style={{ gap: 6 }}>
      {presets.filter((profile) => profile.name !== "Ask").map((profile) => <button key={profile.name} type="button" className="btn btn-sm" onClick={() => update(JSON.stringify(profile, null, 2))}>Start from {profile.name}</button>)}
    </div>
    <Field label="Profile (native settings, as JSON)" htmlFor="execution-profile">
      <textarea id="execution-profile" className="textarea mono xsmall" rows={12} style={{ minHeight: 220 }} value={text} spellCheck={false} onChange={(event) => update(event.target.value)} />
    </Field>
  </div>;
}

function ConsentBlock({ profile, confirmed, setConfirmed }: { profile: ExecutionProfile; confirmed: boolean; setConfirmed: (value: boolean) => void }) {
  return <div className="stack" style={{ gap: 8 }}>
    <ProfileLines profile={profile} />
    <Notice tone="warn">{BOUNDARY_NOTE}</Notice>
    <label className="row small" style={{ gap: 8 }}>
      <input type="checkbox" checked={confirmed} onChange={(event) => setConfirmed(event.target.checked)} />
      <span>I allow the Agent runs I start on this device to use “{profile.name}” without asking me each time.</span>
    </label>
  </div>;
}

/** Settings: the user's default execution profile for every Agent run they
 * start on this device, authorised once, shown, editable and revocable. */
export function ExecutionDefaultSettings() {
  const [current, setCurrent] = useState<ExecutionDefault | null | undefined>(undefined);
  const [editing, setEditing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { void getExecutionDefault().then(setCurrent).catch(() => setCurrent(null)); }, []);
  return <section className="section" aria-label="Agent run execution">
    <div className="section-head-row"><div className="section-head"><h2>Unattended Agent runs</h2>
      <p>What the Codex and Claude Code turns you start on this device may do without asking you, passed to each Agent's own permissions and sandbox from the next turn. Requests from other devices never use it.</p></div>
      <div className="row" style={{ gap: 6 }}>
        <button type="button" className="btn btn-sm" onClick={() => setEditing(true)}>{current ? "Change…" : "Set up…"}</button>
        {current ? <button type="button" className="btn btn-sm btn-ghost" onClick={() => void setExecutionDefault(null, false).then(setCurrent).catch((cause) => setError(errorText(cause, "It could not be revoked.")))}>Revoke</button> : null}
      </div></div>
    {error ? <Notice tone="bad">{error}</Notice> : null}
    <div className="card"><div className="card-body stack" style={{ gap: 6 }}>
      {current === undefined ? <span className="small subtle">Reading…</span>
        : current === null ? <span className="small">Ask: nothing is passed, and each Agent uses its own settings. A headless Claude Code turn declines whatever would prompt.</span>
        : <><span className="small"><strong>{current.profile.name}</strong> · authorised {formatTimestamp(current.authorizedAt * 1000)} · configured, not verified</span><ProfileLines profile={current.profile} /></>}
    </div></div>
    {editing ? <DefaultDialog initial={current?.profile ?? null} onClose={() => setEditing(false)}
      onSaved={(saved) => { setCurrent(saved); setEditing(false); }} /> : null}
  </section>;
}

function DefaultDialog({ initial, onClose, onSaved }: { initial: ExecutionProfile | null; onClose: () => void; onSaved: (saved: ExecutionDefault | null) => void }) {
  const [profile, setProfile] = useState<ExecutionProfile | null>(initial);
  const [problem, setProblem] = useState<string | null>(null);
  const [confirmed, setConfirmed] = useState(false);
  const [pending, setPending] = useState(false);
  const save = async () => {
    if (!profile) return;
    setPending(true);
    try { onSaved(await setExecutionDefault(profile, confirmed)); } catch (cause) { setProblem(errorText(cause, "It could not be saved.")); } finally { setPending(false); }
  };
  return <Dialog title="Default for your Agent runs" onClose={onClose}
    description="Every Codex or Claude Code turn you start on this device runs with this, from its next turn."
    footer={<><button type="button" className="btn btn-sm" onClick={onClose}>Cancel</button>
      <button type="button" className="btn btn-sm btn-primary" disabled={pending || !profile || !confirmed || problem !== null} onClick={() => void save()}>Authorise</button></>}>
    <div className="stack-lg">
      <ProfileEditor initial={initial} onChange={(next, nextProblem) => { setProfile(next); setProblem(nextProblem); setConfirmed(false); }} />
      {problem ? <Notice tone="bad">{problem}</Notice> : null}
      {profile && !problem ? <ConsentBlock profile={profile} confirmed={confirmed} setConfirmed={setConfirmed} /> : null}
    </div>
  </Dialog>;
}

/** Settings: how this device tells its user that a run they started ended
 * or waits for them. No Pastey cloud: a local notification, and optionally a program the
 * user chose (which can email, text or push with the user's own tools). */
export function NotificationSettingsSection() {
  const [settings, setSettings] = useState<NotificationSettings | null>(null);
  const [program, setProgram] = useState("");
  const [message, setMessage] = useState<{ tone: "ok" | "bad"; text: string } | null>(null);
  useEffect(() => {
    void getNotificationSettings().then((read) => { setSettings(read); setProgram(read.command.join(" ")); }).catch(() => setSettings({ local: true, command: [], includeDetails: false }));
  }, []);
  if (!settings) return null;
  const save = async (next: NotificationSettings) => {
    setMessage(null);
    try { await setNotificationSettings(next); setSettings(next); setMessage({ tone: "ok", text: "Saved." }); }
    catch (cause) { setMessage({ tone: "bad", text: errorText(cause, "It could not be saved.") }); }
  };
  const command = program.trim() ? program.trim().split(/\s+/) : [];
  // Maris shows a local notification on macOS and Linux only; on Windows the
  // program below is the way to be told.
  const localAvailable = !(typeof navigator !== "undefined" && /Win/.test(navigator.platform || navigator.userAgent));
  return <section className="section" aria-label="Agent run notifications">
    <div className="section-head-row"><div className="section-head"><h2>When an Agent run needs you</h2>
      <p>While Maris is not in front, you are told when a run you started finishes, fails, ends with an unknown outcome or leaves commands running, and once when it waits for an approval. A notification only says what happened: you answer in Maris or in the Agent, where every approval stays bound to the exact request.</p></div>
      <button type="button" className="btn btn-sm" onClick={() => void testNotification().then((problems) => setMessage(problems.length ? { tone: "bad", text: problems.join("; ") } : { tone: "ok", text: "Test sent." }))}>Send a test</button></div>
    {message ? <Notice tone={message.tone}>{message.text}</Notice> : null}
    <div className="card"><div className="card-body stack" style={{ gap: 10 }}>
      <label className="row small" style={{ gap: 8 }}>
        <input type="checkbox" checked={localAvailable && settings.local} disabled={!localAvailable} onChange={(event) => void save({ ...settings, local: event.target.checked })} />
        <span>Show a notification on this device{localAvailable ? null : <span className="subtle"> (macOS and Linux only; on Windows, run a program below)</span>}</span>
      </label>
      <Field label="Also run a program (full path, then arguments)" htmlFor="notify-program"
        hint="It receives one JSON argument last. Use it to email, text or push with your own tools. Leave empty for none.">
        <input id="notify-program" className="input input-sm mono" value={program} placeholder="/usr/local/bin/my-notify --to me" onChange={(event) => setProgram(event.target.value)}
          onBlur={() => void save({ ...settings, command })} />
      </Field>
      <label className="row small" style={{ gap: 8 }}>
        <input type="checkbox" checked={settings.includeDetails} onChange={(event) => void save({ ...settings, command, includeDetails: event.target.checked })} />
        <span>Send the program what happened (Agent, folder, outcome). Otherwise it learns only that something needs you, and nothing leaves this device unless your program sends it.</span>
      </label>
    </div></div>
  </section>;
}

/** Settings: folders where the Codex runs this user starts may use the network
 * from inside their sandbox. Codex 0.170 can only allow all outbound
 * traffic, so it is never in a preset: each folder is the user's own grant. */
export function CodexNetworkFolders() {
  const [folders, setFolders] = useState<Array<[string, number]> | null>(null);
  const [pending, setPending] = useState<string | null>(null);
  const [confirmed, setConfirmed] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = () => void listCodexNetworkFolders().then(setFolders).catch(() => setFolders([]));
  useEffect(load, []);
  const choose = async () => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") { setPending(picked); setConfirmed(false); setError(null); }
  };
  const allow = async () => {
    if (!pending) return;
    try { await setCodexNetworkFolder(pending, true, confirmed); setPending(null); load(); }
    catch (cause) { setError(errorText(cause, "It could not be allowed.")); }
  };
  return <section className="section" aria-label="Codex network by folder">
    <div className="section-head-row"><div className="section-head"><h2>Network for Codex, by folder</h2>
      <p>Under a sandboxed profile, Codex works with network off. Codex can only allow all outbound traffic, not a list of hosts, so you allow it one project folder at a time (subfolders included). It applies inside Codex's sandbox, from the next turn you start there.</p></div>
      <button type="button" className="btn btn-sm" onClick={() => void choose()}>Allow a folder…</button></div>
    {error ? <Notice tone="bad">{error}</Notice> : null}
    <div className="card"><div className="card-body stack" style={{ gap: 6 }}>
      {folders === null ? <span className="small subtle">Reading…</span>
        : folders.length === 0 ? <span className="small">No folder: sandboxed Codex runs never reach the network.</span>
        : folders.map(([path, at]) => <div key={path} className="row" style={{ gap: 8 }}>
          <span className="small mono" style={{ flex: 1 }}>{path}</span>
          <span className="xsmall subtle">allowed {formatTimestamp(at * 1000)}</span>
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => void setCodexNetworkFolder(path, false, false).then(load)}>Withdraw</button>
        </div>)}
    </div></div>
    {pending ? <Dialog title="Allow Codex network in this folder?" onClose={() => setPending(null)}
      description={pending}
      footer={<><button type="button" className="btn btn-sm" onClick={() => setPending(null)}>Cancel</button>
        <button type="button" className="btn btn-sm btn-primary" disabled={!confirmed} onClick={() => void allow()}>Allow</button></>}>
      <div className="stack" style={{ gap: 8 }}>
        <Notice tone="warn">Codex runs you start in this folder or inside it may reach any host on the internet from inside their sandbox: package registries, but also anything else. Codex's own approvals and auto-review still apply to what leaves the sandbox. Your execution profile's other settings are unchanged.</Notice>
        <label className="row small" style={{ gap: 8 }}>
          <input type="checkbox" checked={confirmed} onChange={(event) => setConfirmed(event.target.checked)} />
          <span>I allow Codex runs in this folder to use the network.</span>
        </label>
      </div>
    </Dialog> : null}
  </section>;
}
