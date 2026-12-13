import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { discoverNativeSessions, listRemoteSharedWorkspaces, type LocalNativeSession, type SharedWorkspace } from "../../lib/tauri";
import { relativeTime } from "../../lib/nativeSessions";
import {
  attachConversationSource, continueSessionWith, detachConversationSource, folderName as folderLabel, getConversationLineage, getSessionLineage, listConversationSources, MAX_SOURCES, newConversationId, providerLabel, sourcePlace,
  type AgentProvider, type Lineage, type SessionLineage, type Source, type SourceInput,
} from "../../lib/runs";
import { CLAUDE_CODE_AGENT_ID, CODEX_AGENT_ID, type ConversationAgentId } from "./AgentTaskLifecycle";
import { Dialog, errorText, Icon, ListRow, Notice, Segmented } from "./ui";

export function agentProvider(agentId: ConversationAgentId): AgentProvider {
  return agentId === CLAUDE_CODE_AGENT_ID ? "claude_code" : "codex";
}

const SOURCE_NOTE = "The Agent gets a short note naming these sessions and five read-only tools, and reads what it decides to, turn by turn. Maris sends no summary and changes nothing in them. Detach to end its access at once.";

/** The sessions this conversation's Agent may read, with Attach and
 * Detach. The grant belongs to this one conversation (`conversationId`):
 * its first turn binds it to its Agent and place, and the session that
 * turn runs in binds it for good, so no other conversation in the same
 * folder inherits it. It is kept here wherever the conversation runs; a
 * turn on a paired device reads through this device. */
export function SourcesStrip({ conversationId, folders, disabled }: {
  conversationId: string;
  /** This device's folders the user added, to attach sessions from. */
  folders: readonly string[];
  disabled?: boolean;
}) {
  const [sources, setSources] = useState<Source[]>([]);
  const [lineage, setLineage] = useState<Lineage | null>(null);
  const [attaching, setAttaching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    setError(null);
    listConversationSources(conversationId).then(setSources).catch((cause) => setError(errorText(cause, "Maris could not read this conversation's sources.")));
    getConversationLineage(conversationId).then(setLineage).catch(() => setLineage(null));
  }, [conversationId]);
  useEffect(load, [load]);
  const detach = (id: string | null) => void detachConversationSource(conversationId, id).then(setSources).catch((cause) => setError(errorText(cause, "It could not be detached.")));
  const continued = lineage ? sources.find((source) => source.provider === lineage.source.provider && source.sessionId === lineage.source.sessionId) ?? null : null;
  return <div className="sources" aria-label="Sessions this Agent may read">
    {lineage ? <p className="small muted" style={{ margin: "0 0 4px" }}>Continues {continued ? `${continued.id}: ` : ""}“{lineage.source.title || `${providerLabel(lineage.source.provider)} session`}” ({providerLabel(lineage.source.provider)}, {sourcePlace(lineage.source)}){continued ? "" : ", no longer attached"}.</p> : null}
    <div className="row row-wrap" style={{ gap: 6 }}>
      {sources.map((source) => <span key={source.id} className="badge source-chip" title={`${source.title || "Untitled"}: ${providerLabel(source.provider)} session in ${sourcePlace(source)}. The Agent calls it ${source.id}.`}>
        <strong>{source.id}</strong><span className="source-title">{source.title || `${providerLabel(source.provider)} session`}</span><span>· {sourcePlace(source)}</span>
        <button type="button" className="btn btn-ghost btn-icon btn-sm" aria-label={`Detach ${source.id}`} title="Detach: the Agent can no longer read it" disabled={disabled} onClick={() => detach(source.id)}><Icon name="close" small /></button>
      </span>)}
      <button type="button" className="btn btn-ghost btn-sm" disabled={disabled || sources.length >= MAX_SOURCES} title={sources.length >= MAX_SOURCES ? `At most ${MAX_SOURCES} sessions` : "Let this Agent read another session"} onClick={() => setAttaching(true)}><Icon name="plus" small />Attach a session…</button>
      {sources.length > 1 ? <button type="button" className="btn btn-link small" disabled={disabled} onClick={() => detach(null)}>Detach all</button> : null}
    </div>
    {error ? <p className="error-text" role="alert">{error}</p> : null}
    {attaching ? <AttachSessionDialog folders={folders} attached={sources} onClose={() => setAttaching(false)}
      onAttach={(input) => attachConversationSource(conversationId, input).then((next) => { setSources(next); setAttaching(false); })} /> : null}
  </div>;
}

/** A session's lineage as this device recorded it, for its own view: what
 * it continues, and where it was continued. `hostRef`: the paired device
 * the session is on (null for this device); a conversation this device
 * began there is matched by the exact session that device reported.
 * Nothing when there is none. */
export function SessionLineageLine({ provider, sessionId, hostRef = null }: { provider: AgentProvider; sessionId: string; hostRef?: string | null }) {
  const [lineage, setLineage] = useState<SessionLineage | null>(null);
  useEffect(() => {
    setLineage(null);
    getSessionLineage(provider, sessionId, hostRef).then(setLineage).catch(() => setLineage(null));
  }, [provider, sessionId, hostRef]);
  if (!lineage || (!lineage.continues.length && !lineage.continuedIn.length)) return null;
  const when = (at: number) => relativeTime(at * 1000);
  return <div className="small muted" aria-label="Lineage" style={{ padding: "4px 0" }}>
    {lineage.continues.map((entry) => <p key={entry.id} style={{ margin: 0 }}>Continues “{entry.source.title || `${providerLabel(entry.source.provider)} session`}” ({providerLabel(entry.source.provider)}, {sourcePlace(entry.source)}), since {when(entry.at)}.</p>)}
    {lineage.continuedIn.map((entry) => <p key={entry.id} style={{ margin: 0 }}>Continued with {providerLabel(entry.provider)} in {entry.place}, {when(entry.at)}.</p>)}
  </div>;
}

/** Picks one of this device's sessions, in the folders the user added. A
 * session on another device is attached from that session's own view. */
function AttachSessionDialog({ folders, attached, onClose, onAttach }: {
  folders: readonly string[];
  attached: readonly Source[];
  onClose: () => void;
  onAttach: (input: SourceInput) => Promise<void>;
}) {
  const [sessions, setSessions] = useState<LocalNativeSession[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  useEffect(() => {
    if (!folders.length) { setSessions([]); return; }
    discoverNativeSessions(folders.slice(0, 8), {}).then((found) => setSessions(found.sessions)).catch((cause) => { setSessions([]); setError(errorText(cause, "Maris could not list the sessions.")); });
  }, [folders]);
  const taken = new Set(attached.map((source) => `${source.provider}:${source.sessionId}`));
  const choose = async (session: LocalNativeSession) => {
    setPending(true); setError(null);
    try {
      await onAttach({ provider: session.provider, sessionId: session.sessionId, title: session.title ?? "", location: { kind: "local", folder: session.workspace } });
    } catch (cause) { setError(errorText(cause, "It could not be attached.")); } finally { setPending(false); }
  };
  return <Dialog title="Attach a session" onClose={onClose} description={SOURCE_NOTE}>
    {error ? <Notice tone="bad">{error}</Notice> : null}
    {sessions === null ? <p className="small subtle">Reading sessions…</p>
      : sessions.length ? <div className="card"><div className="list">
        {sessions.map((session) => {
          const key = `${session.provider}:${session.sessionId}`;
          return <ListRow key={key} disabled={pending || taken.has(key)} onClick={() => void choose(session)}
            title={session.title || "(untitled)"}
            meta={`${providerLabel(session.provider)} · ${folderLabel(session.workspace)}${session.lastActivityAtMs ? ` · ${relativeTime(session.lastActivityAtMs)}` : ""}${taken.has(key) ? " · attached" : ""}`} />;
        })}
      </div></div>
        : <p className="small muted">{folders.length ? "No Claude Code or Codex session in the folders you added on this device." : "Add a folder on this device first."} To attach a session on another device, open it there and choose Continue with….</p>}
  </Dialog>;
}

/** Where a continuation runs: a folder on this device, a folder a paired
 * device shares with this one for running Agents there, or (Codex) a
 * folder of this device sent to a paired device for the run, after its
 * Review: one Handoff that moves the folder and the permission to read
 * the session. */
export type ContinueDestination =
  | { kind: "local"; folder: string }
  | { kind: "shared"; hostRef: string; deviceName: string; scopeRef: string; label: string }
  | { kind: "send"; hostRef: string; deviceName: string; folder: string };

/** The session being continued, as its view knows it now. */
export interface ContinueOriginal {
  /** Something runs a turn in it now. */
  running: boolean;
  /** Stops Maris's own turn in it, when that is what runs. */
  stop: (() => Promise<unknown>) | null;
}

/** Starts a conversation, here or on a paired device that lets this one run
 * Agents in a folder it shares, whose Agent may read `source`: the user
 * picks the Agent, the place, and whether to stop the original first. The
 * conversation records that it continues `source` (lineage). */
export function ContinueWithDialog({ source, original, folders, defaultFolder, roomId, devices, onClose, onContinue }: {
  source: SourceInput;
  original: ContinueOriginal;
  folders: readonly string[];
  defaultFolder: string | null;
  roomId: string;
  /** Paired devices connected now. */
  devices: ReadonlyArray<{ hostRef: string; name: string }>;
  onClose: () => void;
  /** `conversationId`: the new conversation the session was attached to. */
  onContinue: (destination: ContinueDestination, agentId: ConversationAgentId, conversationId: string) => void;
}) {
  const [agentId, setAgentId] = useState<ConversationAgentId>(source.provider === "claude_code" ? CLAUDE_CODE_AGENT_ID : CODEX_AGENT_ID);
  const [where, setWhere] = useState<string>("local");
  const [folder, setFolder] = useState<string>(defaultFolder ?? folders[0] ?? "");
  const [shares, setShares] = useState<SharedWorkspace[] | null>(null);
  const [scopeRef, setScopeRef] = useState<string>("");
  /** On a paired device: run in a folder it shares, or send one from here. */
  const [carry, setCarry] = useState<"shared" | "send">("shared");
  const [stopFirst, setStopFirst] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const device = devices.find((candidate) => candidate.hostRef === where) ?? null;
  const offered = folder && !folders.includes(folder) ? [folder, ...folders] : folders;

  // A paired device's folders where this device may run Agents.
  useEffect(() => {
    setShares(null); setScopeRef(""); setError(null);
    if (!device) return;
    let current = true;
    listRemoteSharedWorkspaces(roomId, device.hostRef).then((response) => {
      if (!current) return;
      const runnable = response.scopes.filter((share) => share.agentRequests || share.fullAccess);
      setShares(runnable);
      setScopeRef(runnable[0]?.scopeRef ?? "");
      if (response.outcome !== "ok" && response.outcome !== "not_authorized") setError(`${device.name} could not answer now.`);
    }).catch((cause) => { if (current) { setShares([]); setError(errorText(cause, `Maris could not ask ${device.name}.`)); } });
    return () => { current = false; };
  }, [roomId, device?.hostRef]); // eslint-disable-line react-hooks/exhaustive-deps

  const chooseFolder = async () => {
    const chosen = await open({ directory: true, multiple: false });
    if (typeof chosen === "string") setFolder(chosen);
  };
  const share = shares?.find((candidate) => candidate.scopeRef === scopeRef) ?? null;
  // Only Codex runs in a folder sent from here.
  const sending = !!device && carry === "send" && agentId === CODEX_AGENT_ID;
  const destination: ContinueDestination | null = device
    ? sending ? folder ? { kind: "send", hostRef: device.hostRef, deviceName: device.name, folder } : null
      : share ? { kind: "shared", hostRef: device.hostRef, deviceName: device.name, scopeRef: share.scopeRef, label: share.label } : null
    : folder ? { kind: "local", folder } : null;
  const go = async () => {
    if (!destination) return;
    setPending(true); setError(null);
    try {
      if (stopFirst && original.stop) await original.stop();
      const provider = agentProvider(agentId);
      const conversationId = newConversationId();
      const place = destination.kind === "local" ? `folder “${folderLabel(destination.folder)}” on this device`
        : destination.kind === "send" ? `folder “${folderLabel(destination.folder)}” sent to ${destination.deviceName}`
          : `folder “${destination.label}” on ${destination.deviceName}`;
      await continueSessionWith(conversationId, provider, place, source);
      onContinue(destination, agentId, conversationId);
    } catch (cause) { setError(errorText(cause, "It could not be continued.")); }
    finally { setPending(false); }
  };
  const from = source.location.kind === "local" ? "this device" : source.location.deviceLabel;
  const name = source.title || `${providerLabel(source.provider)} session`;
  const places = [{ value: "local", label: "This device" }, ...devices.map((candidate) => ({ value: candidate.hostRef, label: candidate.name }))];
  return <Dialog title={`Continue “${name.length > 60 ? `${name.slice(0, 59)}…` : name}”`} onClose={onClose}
    description={`A new conversation whose Agent may read this session on ${from}, read-only. On another device, its reads come back through this one, which keeps the permission. ${SOURCE_NOTE}`}
    footer={<><button type="button" className="btn btn-sm" onClick={onClose}>Cancel</button>
      <button type="button" className="btn btn-sm btn-primary" disabled={pending || !destination} onClick={() => void go()}>Continue</button></>}>
    <div className="stack-lg">
      <Segmented label="Agent" value={agentId} options={[{ value: CODEX_AGENT_ID, label: "Codex" }, { value: CLAUDE_CODE_AGENT_ID, label: "Claude Code" }]} disabled={pending} onChange={setAgentId} />
      {devices.length ? <Segmented label="Where" value={where} options={places} disabled={pending} onChange={setWhere} /> : null}
      {device && agentId === CODEX_AGENT_ID ? <Segmented label="Folder" value={carry} options={[{ value: "shared" as const, label: `Shared by ${device.name}` }, { value: "send" as const, label: "Sent from this device" }]} disabled={pending} onChange={setCarry} /> : null}
      {sending ? <p className="small muted">Maris shows you exactly what it sends to {device?.name} and sends nothing until you approve. Codex works on the copy there, reads this session through this device, and the result comes back to be applied here.</p> : null}
      {device && !sending ? shares === null ? <p className="small subtle">Asking {device.name} which folders it lets this device run Agents in…</p>
        : shares.length ? <select className="select" aria-label={`Folder on ${device.name}`} value={scopeRef} disabled={pending} onChange={(event) => setScopeRef(event.target.value)}>
          {shares.map((candidate) => <option key={candidate.scopeRef} value={candidate.scopeRef}>{candidate.label}{candidate.fullAccess ? " · Full Access" : candidate.agentRequests ? " · waits for Accept there" : ""}</option>)}
        </select>
          : <p className="small muted">{device.name} shares no folder where this device may run Agents. On {device.name}, turn on “Agent requests” for a folder it shares with this device.</p>
        : <div className="row" style={{ gap: 6 }}>
          <select className="select" aria-label="Folder on this device" value={folder} disabled={pending} onChange={(event) => setFolder(event.target.value)}>
            {offered.length ? null : <option value="">Choose a folder…</option>}
            {offered.map((path) => <option key={path} value={path}>{folderLabel(path)} · {path}</option>)}
          </select>
          <button type="button" className="btn btn-sm" disabled={pending} onClick={() => void chooseFolder()}><Icon name="folder" small />Choose…</button>
        </div>}
      {original.running ? original.stop
        ? <label className="row small" style={{ gap: 6 }}><input type="checkbox" checked={stopFirst} disabled={pending} onChange={(event) => setStopFirst(event.target.checked)} />Stop its running turn first (otherwise both keep working)</label>
        : <p className="small muted">Something else is running a turn in it now. Maris cannot stop that; both will work at once unless you stop it there.</p>
        : null}
      {error ? <Notice tone="bad">{error}</Notice> : null}
    </div>
  </Dialog>;
}
