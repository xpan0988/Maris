import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { discoverNativeSessions, type LocalNativeSession } from "../../lib/tauri";
import { relativeTime } from "../../lib/nativeSessions";
import {
  attachConversationSource, detachConversationSource, folderName as folderLabel, listConversationSources, MAX_SOURCES, providerLabel, sourcePlace,
  type AgentProvider, type Source, type SourceInput,
} from "../../lib/runs";
import { CLAUDE_CODE_AGENT_ID, CODEX_AGENT_ID, type ConversationAgentId } from "./AgentTaskLifecycle";
import { Dialog, errorText, Icon, ListRow, Notice, Segmented } from "./ui";

export function agentProvider(agentId: ConversationAgentId): AgentProvider {
  return agentId === CLAUDE_CODE_AGENT_ID ? "claude_code" : "codex";
}

const SOURCE_NOTE = "The Agent gets a short note naming these sessions and five read-only tools, and reads what it decides to, turn by turn. Maris sends no summary and changes nothing in them. Detach to end its access at once.";

/** The sessions this conversation's Agent may read, with Attach and
 * Detach. A conversation is one Agent in one folder on this device. */
export function SourcesStrip({ provider, workspace, folders, disabled }: {
  provider: AgentProvider;
  workspace: string;
  /** This device's folders the user added, to attach sessions from. */
  folders: readonly string[];
  disabled?: boolean;
}) {
  const [sources, setSources] = useState<Source[]>([]);
  const [attaching, setAttaching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    setError(null);
    listConversationSources(provider, workspace).then(setSources).catch((cause) => setError(errorText(cause, "Maris could not read this conversation's sources.")));
  }, [provider, workspace]);
  useEffect(load, [load]);
  const detach = (id: string | null) => void detachConversationSource(provider, workspace, id).then(setSources).catch((cause) => setError(errorText(cause, "It could not be detached.")));
  return <div className="sources" aria-label="Sessions this Agent may read">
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
      onAttach={(input) => attachConversationSource(provider, workspace, input).then((next) => { setSources(next); setAttaching(false); })} /> : null}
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

/** Starts a conversation on this device that may read `source`: the user
 * picks the Agent and the folder it works in. */
export function ContinueWithDialog({ source, folders, defaultFolder, onClose, onContinue }: {
  source: SourceInput;
  folders: readonly string[];
  defaultFolder: string | null;
  onClose: () => void;
  onContinue: (folder: string, agentId: ConversationAgentId) => void;
}) {
  const [agentId, setAgentId] = useState<ConversationAgentId>(source.provider === "claude_code" ? CLAUDE_CODE_AGENT_ID : CODEX_AGENT_ID);
  const [folder, setFolder] = useState<string>(defaultFolder ?? folders[0] ?? "");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const offered = folder && !folders.includes(folder) ? [folder, ...folders] : folders;
  const chooseFolder = async () => {
    const chosen = await open({ directory: true, multiple: false });
    if (typeof chosen === "string") setFolder(chosen);
  };
  const go = async () => {
    if (!folder) return;
    setPending(true); setError(null);
    try { await attachConversationSource(agentProvider(agentId), folder, source); onContinue(folder, agentId); }
    catch (cause) { setError(errorText(cause, "It could not be attached.")); }
    finally { setPending(false); }
  };
  const where = source.location.kind === "local" ? "this device" : source.location.deviceLabel;
  const name = source.title || `${providerLabel(source.provider)} session`;
  return <Dialog title={`Continue “${name.length > 60 ? `${name.slice(0, 59)}…` : name}”`} onClose={onClose}
    description={`A new conversation on this device that may read this session on ${where}, read-only. ${SOURCE_NOTE}`}
    footer={<><button type="button" className="btn btn-sm" onClick={onClose}>Cancel</button>
      <button type="button" className="btn btn-sm btn-primary" disabled={pending || !folder} onClick={() => void go()}>Continue</button></>}>
    <div className="stack-lg">
      <Segmented label="Agent" value={agentId} options={[{ value: CODEX_AGENT_ID, label: "Codex" }, { value: CLAUDE_CODE_AGENT_ID, label: "Claude Code" }]} disabled={pending} onChange={setAgentId} />
      <div className="row" style={{ gap: 6 }}>
        <select className="select" aria-label="Folder on this device" value={folder} disabled={pending} onChange={(event) => setFolder(event.target.value)}>
          {offered.length ? null : <option value="">Choose a folder…</option>}
          {offered.map((path) => <option key={path} value={path}>{folderLabel(path)} · {path}</option>)}
        </select>
        <button type="button" className="btn btn-sm" disabled={pending} onClick={() => void chooseFolder()}><Icon name="folder" small />Choose…</button>
      </div>
      {error ? <Notice tone="bad">{error}</Notice> : null}
    </div>
  </Dialog>;
}
