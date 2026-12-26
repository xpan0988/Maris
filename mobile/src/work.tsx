// The work a Companion does on a computer beyond Needs you: sessions and
// their next turn, new conversations with Sources, Continue with…, folders
// other devices share, handoffs and their recovery, and the computer itself.
// Every action names the version the phone read; the computer checks it.

import { QuotaReminder } from "../../src/lib/QuotaReminder";
import { useEffect, useState } from "react";
import {
  agentName,
  approveMovement,
  attachSource,
  bridgeDevices,
  canRetryReturn,
  continueSession,
  continueWith,
  conversationSources,
  detachSource,
  devicesAndPermissions,
  here,
  hostConfiguration,
  hostStatus,
  listMovements,
  listPlaces,
  listSessions,
  newConversation,
  newConversationId,
  problemOf,
  proposeMovement,
  reconcile,
  retryReturn,
  sessionHistory,
  sessionRef,
  sharedPlace,
  sharedWith,
  type Agent,
  type Configuration,
  type DevicesAndPermissions,
  type HostStatus,
  type ModelCatalog,
  type MovementAnswer,
  type Place,
  type PlaceChoice,
  type PlaceRef,
  type Problem,
  type Recovery,
  type Session,
  type SessionHistory,
  type SessionEntry,
  type SharedWith,
  type Sources,
  type TurnOptions,
} from "./core";
import { ago, statusName } from "./words";

export const AGENTS: Agent[] = ["codex", "dsh", "claude_code"];

/** A session as a list shows it, here or on another device. */
export type SessionLike = { lastTurn?: { resetAtMs?: number | null }; provider: Agent; sessionId: string; title?: string | null; status: Session["status"] };

/** A new conversation already set up: Continue with… made it, with its Agent and place. */
export type Draft = { conversationId: string; agent: Agent; place: PlaceChoice };

const hereChoice = (place: Place): PlaceChoice => ({ ref: here(place.placeId), label: place.name, stateVersion: place.stateVersion });
const sameRef = (a: PlaceRef, b: PlaceRef) => JSON.stringify(a) === JSON.stringify(b);

function Bar({ back, onBack, middle }: { back: string; onBack: () => void; middle?: string }) {
  return (
    <div className="bar">
      <button type="button" className="link" onClick={onBack}>{back}</button>
      <span className="meta">{middle ?? ""}</span>
      <span />
    </div>
  );
}

function Trouble({ problem }: { problem: Problem | null }) {
  return problem ? <p className="problem" role="alert">{problem.message}</p> : null;
}

// Model and effort. The catalogs come from the Agents on the computer, which
// it reads by asking them; they are read once per computer while the app runs.

const configurations = new Map<string, Promise<Configuration>>();
/** The computer's configuration, read once per computer while the app runs; a failed read is tried again next time. */
function readConfiguration(hostRef: string): Promise<Configuration> {
  let found = configurations.get(hostRef);
  if (!found) {
    found = hostConfiguration(hostRef);
    found.catch(() => configurations.delete(hostRef));
    configurations.set(hostRef, found);
  }
  return found;
}
function readCatalogs(hostRef: string): Promise<ModelCatalog[]> {
  return readConfiguration(hostRef).then((configuration) => configuration.models);
}

/** The model and effort for a turn, from what the Agent on the computer lists; nothing chosen is its default. */
export function TurnChoices({ hostRef, agent, value, onChange }: { hostRef: string; agent: Agent; value: TurnOptions; onChange: (next: TurnOptions) => void }) {
  const [list, setList] = useState<ModelCatalog[] | null>(null);
  useEffect(() => {
    let stopped = false;
    readCatalogs(hostRef)
      .then((found) => !stopped && setList(found))
      .catch(() => !stopped && setList([]));
    return () => {
      stopped = true;
    };
  }, [hostRef]);
  const catalog = list?.find((item) => item.agent === agent && item.state === "reported");
  if (!catalog) return null;
  const model = catalog.models.find((item) => item.id === value.model);
  const efforts = model?.efforts?.map((effort) => effort.id) ?? catalog.efforts;
  return (
    <>
      {catalog.models.length > 0 ? (
        <label>
          Model
          <select value={value.model ?? ""} onChange={(event) => onChange({ model: event.target.value || null, effort: null })}>
            <option value="">Its default</option>
            {catalog.models.map((item) => <option key={item.id} value={item.id}>{item.displayName}</option>)}
          </select>
        </label>
      ) : null}
      {efforts.length > 0 ? (
        <label>
          Effort
          <select value={value.effort ?? ""} onChange={(event) => onChange({ ...value, effort: event.target.value || null })}>
            <option value="">Its default</option>
            {efforts.map((effort) => <option key={effort} value={effort}>{effort}</option>)}
          </select>
        </label>
      ) : null}
    </>
  );
}

function AgentChoice({ agent, onChange }: { agent: Agent; onChange: (agent: Agent) => void }) {
  return (
    <div className="segments" role="radiogroup">
      {AGENTS.map((item) => (
        <button key={item} type="button" role="radio" aria-checked={agent === item} className={agent === item ? "segment on" : "segment"} onClick={() => onChange(item)}>
          {agentName(item)}
        </button>
      ))}
    </div>
  );
}

/** One session as the desk shows it: its next turn, and Continue with…. */
export function SessionScreen({
  hostRef,
  place,
  session,
  changes,
  backLabel,
  onBack,
  onTask,
  onDraft,
}: {
  hostRef: string;
  place: PlaceRef;
  session: SessionLike;
  changes: number;
  backLabel: string;
  onBack: () => void;
  onTask: (taskId: string) => void;
  onDraft: (draft: Draft) => void;
}) {
  const [history, setHistory] = useState<SessionHistory | null>(null);
  const [text, setText] = useState("");
  const [options, setOptions] = useState<TurnOptions>({ model: null, effort: null });
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [continuing, setContinuing] = useState(false);
  const ref = sessionRef(place, session);
  const key = JSON.stringify(ref);

  useEffect(() => {
    let active = true;
    let timer: number;
    const read = async () => {
      try {
        const next = await sessionHistory(hostRef, JSON.parse(key));
        if (active) setHistory(next);
      } catch (reason) {
        if (active) { setHistory(null); setProblem(problemOf(reason)); }
      }
      if (active) timer = window.setTimeout(read, 8000);
    };
    void read();
    return () => { active = false; window.clearTimeout(timer); };
  }, [hostRef, key, changes]);

  const send = () => {
    if (!history) return;
    setBusy(true);
    setProblem(null);
    continueSession(hostRef, ref, history.stateVersion, text, options)
      .then((started) => {
        setText("");
        onTask(started.status.taskId);
      })
      .catch((reason) => {
        const found = problemOf(reason);
        setProblem(found);
        // It moved on: show where it ends now before the next try.
        if (found.code === "companion_state_moved") sessionHistory(hostRef, ref).then(setHistory).catch(() => undefined);
      })
      .finally(() => setBusy(false));
  };

  const current: SessionLike = history ? (history.snapshot.session as SessionLike) : session;
  const observed = history?.snapshot.session;
  const held = observed?.live?.state === "attached" && observed.resume?.verdict === "unsafe";
  const waiting = observed?.live?.detail?.includes("status waiting");
  const readers = history?.conversations?.filter((conversation) => conversation.sources.length > 0) ?? [];
  return (
    <>
      <Bar back={backLabel} onBack={onBack} middle={[agentName(current.provider), statusName[current.status]].filter(Boolean).join(" · ")} />
      <p className="meta">Engine · {current.provider === "dsh" ? "DSH · interactive approvals unavailable" : current.provider === "codex" ? "Codex" : "Claude Code"}</p>
      {held || waiting ? <p className="hint">{waiting ? `${observed?.live?.detail}. ` : ""}Check {agentName(current.provider)} on its computer. Close the session there before continuing here. You can still use Continue with…</p> : null}
      {current.status === "quota_exhausted" ? <QuotaReminder reset={current.lastTurn?.resetAtMs}
        draft={history && !held && !busy && !text ? () => setText("Continue") : undefined} /> : null}
      <h2>{current.title || "Untitled session"}</h2>
      {!history ? <p className="hint">Reading…</p> : (
        <div className="thread">
          {!history.snapshot.historyComplete ? <p className="hint">Only the latest of it.</p> : null}
          {history.snapshot.recent.length === 0 ? <p className="hint">That device does not share what was said in it.</p> : null}
          {history.snapshot.recent.map((entry, index) => (
            <div key={index} className={entry.role === "user" ? "bubble mine" : "bubble"}>
              <p>{entry.text}</p>
              {entry.role !== "user" ? <span className="meta">{agentName(current.provider)} says</span> : null}
            </div>
          ))}
        </div>
      )}
      <Trouble problem={problem} />
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        <textarea value={text} onChange={(event) => setText(event.target.value)} rows={3} placeholder="The next turn" />
        <TurnChoices hostRef={hostRef} agent={current.provider} value={options} onChange={setOptions} />
        <button type="submit" className="primary" disabled={busy || held || !history || !text.trim() || current.status === "running"}>
          {current.status === "running" ? "It is running" : busy ? "Sending…" : "Send"}
        </button>
      </form>
      {readers.map(reader => <div className="card" key={reader.conversationId}>
        <h2>Sources for this conversation</h2>
        {reader.sources.map(source => <div className="row" key={source.id}>
          <span>{source.id} · {source.title || source.provider} · {source.location.kind === "remote" ? source.location.deviceLabel : "This computer"}</span>
          <button type="button" className="link" disabled={busy} onClick={async () => {
            setBusy(true);
            try {
              await detachSource(hostRef, reader.conversationId, reader.stateVersion, source.id);
              setHistory(await sessionHistory(hostRef, ref));
            } catch (reason) { setProblem(problemOf(reason)); }
            finally { setBusy(false); }
          }}>Remove</button>
        </div>)}
      </div>)}
      {history ? (
        continuing ? (
          <ContinueWithForm
            hostRef={hostRef}
            source={ref}
            sessionPlace={place}
            onCancel={() => setContinuing(false)}
            onDraft={onDraft}
          />
        ) : (
          <button type="button" className="quiet apart" onClick={() => setContinuing(true)}>Continue with…</button>
        )
      ) : null}
    </>
  );
}

/** Continue with…: a new conversation, with another Agent or in another folder, that reads this session. */
function RemoteFolders({ hostRef, onRead }: { hostRef: string; onRead: (shares: SharedWith[]) => void }) {
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const discover = async () => {
    setBusy(true);
    try {
      const peers = bridgeDevices(await devicesAndPermissions(hostRef));
      const results = await Promise.allSettled(peers.filter(p => p.device.connected)
        .map(p => sharedWith(hostRef, p.bridgeId, p.device.hostRef)));
      const shares = results.flatMap(r => r.status === "fulfilled" ? [r.value] : []);
      onRead(shares);
      setMessage(`${shares.length} of ${peers.length} devices replied. Shared destinations need Agent requests. Sources also need Sessions and Agents may read sessions.`);
    } catch (reason) { setMessage(problemOf(reason).message); }
    finally { setBusy(false); }
  };
  return <><button type="button" className="quiet" disabled={busy} onClick={discover}>{busy ? "Checking…" : "Find shared folders and sessions"}</button>
    {message && <p className="hint">{message}</p>}</>;
}

function ContinueWithForm({
  hostRef,
  source,
  sessionPlace,
  onCancel,
  onDraft,
}: {
  hostRef: string;
  source: ReturnType<typeof sessionRef>;
  sessionPlace: PlaceRef;
  onCancel: () => void;
  onDraft: (draft: Draft) => void;
}) {
  const [choices, setChoices] = useState<PlaceChoice[] | null>(null);
  const [chosen, setChosen] = useState(0);
  const [agent, setAgent] = useState<Agent>(source.agent === "codex" ? "dsh" : "codex");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    listPlaces(hostRef)
      .then((answer) => {
        const places = answer.places.map(hereChoice);
        // The session's own folder first: here a Place, or the share it is in.
        const index = places.findIndex((place) => sameRef(place.ref, sessionPlace));
        if (index > 0) places.unshift(...places.splice(index, 1));
        setChoices(places);
      })
      .catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef, JSON.stringify(sessionPlace)]);

  const start = () => {
    const place = choices?.[chosen];
    if (!place) return;
    setBusy(true);
    setProblem(null);
    const conversationId = newConversationId();
    conversationSources(hostRef, conversationId)
      .then((empty) => continueWith(hostRef, conversationId, empty.stateVersion, agent, place.ref, source))
      .then(() => onDraft({ conversationId, agent, place }))
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <div className="card apart">
      <p>Start a new conversation that reads this session.</p>
      <AgentChoice agent={agent} onChange={setAgent} />
      <label className="field">
        In
        <select value={chosen} onChange={(event) => setChosen(Number(event.target.value))}>
          {choices?.map((place, index) => <option key={index} value={index}>{place.label}</option>)}
        </select>
      </label>
      <RemoteFolders hostRef={hostRef} onRead={shares => {
        setChosen(0);
        setChoices(previous => [...(previous ?? []).filter(p => p.ref.kind === "here"),
          ...shares.flatMap(s => s.scopes.filter(e => e.scope.agentRequests).map(e => sharedPlace(s, e)))]);
      }} />
      {choices && choices.length === 0 ? <p className="hint">This computer has no folder open at its desk yet.</p> : null}
      <Trouble problem={problem} />
      <div className="actions">
        <button type="button" className="quiet" disabled={busy} onClick={onCancel}>Cancel</button>
        <button type="button" className="primary" disabled={busy || !choices?.length} onClick={start}>{busy ? "Setting up…" : "Next"}</button>
      </div>
    </div>
  );
}

/** The first turn of a new conversation, in a folder of this computer or one a device shares, optionally reading sessions. */
export function NewConversationScreen({
  hostRef,
  start: initial,
  draft,
  onBack,
  onTask,
}: {
  hostRef: string;
  /** A folder chosen before, such as one another device shares. */
  start?: PlaceChoice;
  draft?: Draft;
  onBack: () => void;
  onTask: (taskId: string) => void;
}) {
  const fixed = draft?.place ?? initial;
  const [choices, setChoices] = useState<PlaceChoice[] | null>(fixed ? [fixed] : null);
  const [chosen, setChosen] = useState(0);
  const [agent, setAgent] = useState<Agent>(draft?.agent ?? "codex");
  const [options, setOptions] = useState<TurnOptions>({ model: null, effort: null });
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  // Sources: made only once the user adds one (or Continue with… did).
  const [conversationId, setConversationId] = useState<string | null>(draft?.conversationId ?? null);
  const [sources, setSources] = useState<Sources | null>(null);
  const [readable, setReadable] = useState<{ label: string; ref: ReturnType<typeof sessionRef> }[]>([]);
  const [query, setQuery] = useState("");
  const [remote, setRemote] = useState<typeof readable>([]);
  const [adding, setAdding] = useState("");

  useEffect(() => {
    if (fixed) return;
    listPlaces(hostRef)
      .then((answer) => setChoices(answer.places.map(hereChoice)))
      .catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef, fixed]);

  useEffect(() => {
    if (conversationId) conversationSources(hostRef, conversationId).then(setSources).catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef, conversationId]);

  // The sessions it may be given to read: those in this computer's Places.
  useEffect(() => {
    listSessions(hostRef)
      .then((answer) =>
        setReadable(
          answer.sessions
            .filter((entry) => entry.placeId)
            .map((entry) => ({
              label: `${entry.session.title || "Untitled session"} · ${agentName(entry.session.provider)}`,
              ref: sessionRef(here(entry.placeId!), entry.session),
            }))
        )
      )
      .catch(reason => setProblem(problemOf(reason)));
  }, [hostRef]);

  const place = choices?.[chosen];
  const attach = () => {
    const picked = [...readable, ...remote].find(item => JSON.stringify(item.ref) === adding);
    if (!picked) return;
    setBusy(true);
    setProblem(null);
    const id = conversationId ?? newConversationId();
    (sources && conversationId ? Promise.resolve(sources) : conversationSources(hostRef, id))
      .then((current) => attachSource(hostRef, id, current.stateVersion, picked.ref))
      .then((next) => {
        setConversationId(id);
        setSources(next);
        setAdding("");
      })
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };
  const detach = (sourceId: string) => {
    if (!conversationId || !sources) return;
    setBusy(true);
    detachSource(hostRef, conversationId, sources.stateVersion, sourceId)
      .then(setSources)
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };
  const start = () => {
    if (!place) return;
    setBusy(true);
    setProblem(null);
    newConversation(hostRef, place, agent, text, options, conversationId)
      .then((started) => onTask(started.status.taskId))
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <>
      <Bar back="Back" onBack={onBack} />
      <h2>{draft ? "Continue with" : "New conversation"}</h2>
      {choices && choices.length === 0 ? <p className="hint">Choose a folder on the computer first: the phone works only in folders the desk has opened.</p> : null}
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          start();
        }}
      >
        <label>
          Folder
          <select value={chosen} disabled={!!fixed} onChange={(event) => setChosen(Number(event.target.value))}>
            {choices?.map((item, index) => <option key={index} value={index}>{item.label}</option>)}
          </select>
        </label>
        {place?.ref.kind === "shared" ? <p className="hint">The device checks access. Its user may need to accept unless Full Access applies.</p> : null}
        {draft ? <p className="hint">With {agentName(draft.agent)}.</p> : <AgentChoice agent={agent} onChange={setAgent} />}
        <textarea value={text} onChange={(event) => setText(event.target.value)} rows={4} placeholder="What should it do?" />
        <TurnChoices hostRef={hostRef} agent={agent} value={options} onChange={setOptions} />
        <Trouble problem={problem} />
        <button type="submit" className="primary" disabled={busy || !place || !text.trim()}>{busy ? "Starting…" : "Start"}</button>
      </form>
      <h2>Sessions it may read</h2>
      {sources && sources.sources.length > 0 ? (
        <ul className="list">
          {sources.sources.map((source) => (
            <li key={source.id}>
              <div className="row">
                <span className="stack">
                  <span className="title">{source.id} · {source.title || "Untitled session"}</span>
                  <span className="meta">
                    {agentName(source.provider)}
                    {source.location.kind === "remote" ? ` · ${source.location.folderLabel} on ${source.location.deviceLabel}` : ""}
                  </span>
                </span>
                <button type="button" className="link" disabled={busy} onClick={() => detach(source.id)}>Remove</button>
              </div>
            </li>
          ))}
        </ul>
      ) : (
        <p className="hint">None: it starts without reading other sessions.</p>
      )}
      <p className="hint">Read-only access for this conversation. The Agent chooses what to read. Removing a source stops future reads.</p>
      <RemoteFolders hostRef={hostRef} onRead={shares => {
        setAdding("");
        setRemote(shares.flatMap(s => s.sessions.flatMap(({ session }) => {
          const scope = s.scopes.find(e => e.scope.scopeRef === session.scopeRef);
          return scope?.scope.agentReads && scope.scope.readSessions ? [{
            label: `${session.title || "Untitled session"} · ${agentName(session.provider)} · ${scope.scope.label} on ${s.deviceName}`,
            ref: sessionRef(sharedPlace(s, scope).ref, session),
          }] : [];
        })));
      }} />
      {readable.length + remote.length > 0 ? (
        <div className="form">
          <input type="search" placeholder="Search sessions or Agents" value={query} onChange={event => { setAdding(""); setQuery(event.target.value); }} />
          <select value={adding} onChange={(event) => setAdding(event.target.value)} aria-label="A session it may read">
            <option value="">Choose a session…</option>
            {[...readable, ...remote].filter(item => item.label.toLowerCase().includes(query.trim().toLowerCase())).map(item => <option key={JSON.stringify(item.ref)} value={JSON.stringify(item.ref)}>{item.label}</option>)}
          </select>
          <button type="button" className="quiet" disabled={busy || adding === ""} onClick={attach}>Let it read this session</button>
        </div>
      ) : null}
    </>
  );
}

/** What one device of a Bridge shares with this computer: its folders and the sessions there. */
export function SharedScreen({
  hostRef,
  bridgeId,
  deviceHostRef,
  label,
  onBack,
  onSession,
  onStart,
}: {
  hostRef: string;
  bridgeId: string;
  deviceHostRef: string;
  label: string;
  onBack: () => void;
  onSession: (place: PlaceRef, session: SessionLike) => void;
  onStart: (place: PlaceChoice) => void;
}) {
  const [shared, setShared] = useState<SharedWith | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    sharedWith(hostRef, bridgeId, deviceHostRef).then(setShared).catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef, bridgeId, deviceHostRef]);

  return (
    <>
      <Bar back="Back" onBack={onBack} />
      <h2>Shared by {shared?.deviceName ?? label}</h2>
      <Trouble problem={problem} />
      {!shared && !problem ? <p className="hint">Asking {label}…</p> : null}
      {shared && shared.scopes.length === 0 ? <p className="hint">{shared.deviceName} shares no folder with this computer.</p> : null}
      {shared && shared.scopes.length > 0 ? (
        <ul className="list">
          {shared.scopes.map((entry) => (
            <li key={entry.scope.scopeRef}>
              <div className="row">
                <span className="stack">
                  <span className="title">{entry.scope.label}</span>
                  <span className="meta">
                    {[entry.scope.readSessions ? "sessions" : null, entry.scope.agentRequests ? "may ask to run Agents" : null, entry.scope.agentReads ? "Agents may read sessions" : null].filter(Boolean).join(" · ") || "listed only"}
                  </span>
                </span>
                {entry.scope.agentRequests ? (
                  <button type="button" className="link" onClick={() => onStart(sharedPlace(shared, entry))}>New</button>
                ) : null}
              </div>
            </li>
          ))}
        </ul>
      ) : null}
      {shared && shared.sessions.length > 0 ? (
        <>
          <h2>Sessions there</h2>
          <ul className="list">
            {shared.sessions.map(({ session }) => {
              const scope = shared.scopes.find((entry) => entry.scope.scopeRef === session.scopeRef);
              return (
                <li key={`${session.provider}:${session.sessionId}`}>
                  <button
                    type="button"
                    className="row"
                    onClick={() =>
                      onSession({ kind: "shared", bridge_id: shared.bridgeId, host_ref: shared.hostRef, scope_ref: session.scopeRef }, session)
                    }
                  >
                    <span className="stack">
                      <span className="title">{session.title || "Untitled session"}</span>
                      <span className="meta">{agentName(session.provider)} · {scope?.scope.label ?? session.workspaceLabel}</span>
                    </span>
                    <span className="meta">{statusName[session.status] || ago(session.lastActivityAtMs ?? undefined)}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        </>
      ) : null}
    </>
  );
}

const movementWords: Record<string, string> = {
  review: "Being prepared",
  awaiting_approval: "Waits for approval",
  transferring_to_agent: "Sending",
  agent_running: "Sent to the other computer. Open the run to check for approval or progress.",
  returning_result: "Returning the result",
  applying_result: "Applying the result",
  completed: "Done",
  conflict_recovery_required: "The folder changed here meanwhile",
  failed: "Failed",
  cancelled: "Stopped",
  interrupted: "Interrupted",
};

/** Handoffs and work on other devices whose outcome needs resolving, as the desk's recovery card shows them. */
export function MovementsScreen({ hostRef, changes, onBack, onHandoff, onTask }: { hostRef: string; changes: number; onBack: () => void; onHandoff: () => void; onTask: (taskId: string) => void }) {
  const [list, setList] = useState<Recovery[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [told, setTold] = useState<string | null>(null);

  const read = () => listMovements(hostRef).then((answer) => setList(answer.movements)).catch((reason) => setProblem(problemOf(reason)));
  useEffect(() => {
    void read();
    const timer = window.setInterval(read, 6000);
    return () => window.clearInterval(timer);
  }, [hostRef, changes]);

  const act = (work: Promise<unknown>, done: string) => {
    setBusy(true);
    setProblem(null);
    setTold(null);
    work
      .then(() => setTold(done))
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => {
        setBusy(false);
        void read();
      });
  };

  return (
    <>
      <Bar back="Back" onBack={onBack} />
      <h2>Handoffs and recovery</h2>
      <Trouble problem={problem} />
      {told ? <p className="hint">{told}</p> : null}
      {!list ? <p className="hint">Reading…</p> : list.length === 0 ? <p className="hint">Nothing needs resolving. Handoffs underway show under Running now, with the Agents' sessions.</p> : null}
      {list?.map((recovery) => {
        const { task, movement, targetHostRef } = recovery.projection;
        return (
          <div key={`${recovery.bridgeId}:${task.taskId}`} className="card">
            <p>{agentName(task.agentId)} in {task.workspaceName}</p>
            <p className="meta">{task.code === "native_agent_quota_exhausted" ? "Quota exhausted" : (statusName[task.state] ?? task.state) + (task.code ? ` (${task.code})` : "")}</p>
            {movement ? (
              <>
                <p className="meta">{movementWords[movement.state] ?? movement.state}{movement.code ? ` (${movement.code})` : ""}</p>
                {movement.reviewSummary ? <p className="meta">{movement.reviewSummary}</p> : null}
              </>
            ) : null}
            {movement?.state === "conflict_recovery_required" && <p className="hint">The original changed. Open recovery on the sending computer to compare the preserved result before applying changes.</p>}
            {targetHostRef ? <p className="hint">Reconcile asks the other device for its latest record. Nothing runs again.</p> : null}
            {canRetryReturn(movement) ? <p className="hint">The result is kept there; Retry delivers it again without running Codex.</p> : null}
            <div className="actions">
              {targetHostRef ? (
                <button type="button" className="quiet" disabled={busy} onClick={() => act(reconcile(hostRef, recovery), "Asked. The answer shows here once that device replies.")}>Reconcile</button>
              ) : null}
              {movement && canRetryReturn(movement) ? (
                <button type="button" className="primary" disabled={busy} onClick={() => act(retryReturn(hostRef, recovery, movement.movementId), "Delivering the result again.")}>Retry the return</button>
              ) : null}
              <button type="button" className="quiet" onClick={() => onTask(task.taskId)}>Open the run</button>
            </div>
          </div>
        );
      })}
      <button type="button" className="quiet apart" onClick={onHandoff}>Hand off a folder…</button>
    </>
  );
}

/** Sends a folder of this computer to a device of a Bridge for Codex to run a task there; the result comes back and applies here. */
export function HandoffScreen({ hostRef, onBack, onTask }: { hostRef: string; onBack: () => void; onTask: (taskId: string) => void }) {
  const [places, setPlaces] = useState<Place[] | null>(null);
  const [devices, setDevices] = useState<ReturnType<typeof bridgeDevices> | null>(null);
  const [placeIndex, setPlaceIndex] = useState(0);
  const [deviceIndex, setDeviceIndex] = useState(0);
  const [text, setText] = useState("");
  const [proposed, setProposed] = useState<MovementAnswer | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    listPlaces(hostRef).then((answer) => setPlaces(answer.places)).catch((reason) => setProblem(problemOf(reason)));
    devicesAndPermissions(hostRef).then((answer) => setDevices(bridgeDevices(answer))).catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef]);

  const [sessions, setSessions] = useState<SessionEntry[]>([]);
  const [sourceKey, setSourceKey] = useState("");
  const place = places?.[placeIndex];
  const candidates = sessions.filter(entry => entry.placeId === place?.placeId);
  const keyOf = (entry: SessionEntry) => JSON.stringify([entry.session.provider, entry.session.sessionId]);
  const selected = candidates.find(entry => keyOf(entry) === sourceKey);
  const sourceLabel = (entry: SessionEntry) => `${agentName(entry.session.provider)} · ${entry.session.title || "Untitled session"} · ${entry.session.sessionId.slice(-8)}`;
  useEffect(() => {
    listSessions(hostRef).then(result => setSessions(result.sessions)).catch(reason => setProblem(problemOf(reason)));
  }, [hostRef]);
  const target = devices?.[deviceIndex];
  const propose = () => {
    if (!place || !target) return;
    setBusy(true);
    setProblem(null);
    const prepare = async () => {
      const id = selected ? newConversationId() : null;
      if (selected && id) {
        const empty = await conversationSources(hostRef, id);
        await attachSource(hostRef, id, empty.stateVersion, sessionRef(here(place.placeId), selected.session));
      }
      return proposeMovement(hostRef, place, target.bridgeId, target.device.hostRef, text, id);
    };
    prepare().then(setProposed)
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };
  const approve = () => {
    if (!proposed || !target) return;
    setBusy(true);
    setProblem(null);
    approveMovement(hostRef, target.bridgeId, proposed)
      .then(setProposed)
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  if (proposed) {
    const movement = proposed.movement;
    return (
      <>
        <Bar back="Back" onBack={onBack} />
        <h2>Hand off</h2>
        <div className="card">
          <p>{movementWords[movement.state] ?? movement.state}</p>
          {movement.state === "awaiting_approval" && movement.reviewSummary ? <p className="meta">{movement.reviewSummary}</p> : null}
          {movement.state === "awaiting_approval" ? (
            <ol className="meta">
              <li>Send “{movement.sourceWorkspaceName}” to {target?.device.label}.</li>
              {selected && <li>Allow Codex to read {sourceLabel(selected)} through this computer for this run.</li>}
              <li>Ask that device to run Codex. It runs only if that device accepts.</li>
              <li>Return and apply the result here if the folder is unchanged.</li>
            </ol>
          ) : null}
          <Trouble problem={problem} />
          {movement.state === "awaiting_approval" ? (
            <button type="button" className="primary" disabled={busy} onClick={approve}>{busy ? "Sending…" : "Approve and send"}</button>
          ) : (
            <>
              <p className="meta">The result returns here when Codex is done; Handoffs and recovery shows it if it needs you.</p>
              <button type="button" className="quiet" onClick={() => onTask(movement.taskId)}>Open the run</button>
            </>
          )}
        </div>
      </>
    );
  }

  return (
    <>
      <Bar back="Back" onBack={onBack} />
      <h2>Hand off a folder</h2>
      <p className="hint">Codex runs on the other device in a copy of the folder; the result returns here and is applied only if the folder is unchanged.</p>
      {devices && devices.length === 0 ? <p className="hint">This computer has no paired device to hand off to.</p> : null}
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          propose();
        }}
      >
        <label>
          Folder
          <select disabled={busy} value={placeIndex} onChange={(event) => { setSourceKey(""); setPlaceIndex(Number(event.target.value)); }}>
            {places?.map((item, index) => <option key={item.placeId} value={index}>{item.name}</option>)}
          </select>
        </label>
        <label>
          To
          <select disabled={busy} value={deviceIndex} onChange={(event) => setDeviceIndex(Number(event.target.value))}>
            {devices?.map((item, index) => (
              <option key={`${item.bridgeId}:${item.device.hostRef}`} value={index}>
                {item.device.label}{item.device.connected ? "" : " (not connected)"}
              </option>
            ))}
          </select>
        </label>
        {candidates.length > 0 && <label>Session Codex may read
          <select disabled={busy} value={sourceKey} onChange={event => setSourceKey(event.target.value)}>
            <option value="">No session access</option>
            {candidates.map(entry => <option value={keyOf(entry)} key={keyOf(entry)}>{sourceLabel(entry)}</option>)}
          </select>
        </label>}
        <textarea disabled={busy} value={text} onChange={(event) => setText(event.target.value)} rows={4} placeholder="What should Codex do there?" />
        <Trouble problem={problem} />
        <button type="submit" className="primary" disabled={busy || !place || !target || !text.trim()}>{busy ? "Preparing…" : "Review what is sent"}</button>
      </form>
    </>
  );
}

const yes = (value: boolean) => (value ? "On" : "Off");

/** The computer as its desk shows it, read only: who it is, its devices and permissions, and how runs start. */
export function ComputerScreen({ hostRef, onBack, onShared }: { hostRef: string; onBack: () => void; onShared: (bridgeId: string, deviceHostRef: string, label: string) => void }) {
  const [status, setStatus] = useState<HostStatus | null>(null);
  const [devices, setDevices] = useState<DevicesAndPermissions | null>(null);
  const [configuration, setConfiguration] = useState<Configuration | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    const failed = (reason: unknown) => setProblem(problemOf(reason));
    hostStatus(hostRef).then(setStatus).catch(failed);
    devicesAndPermissions(hostRef).then(setDevices).catch(failed);
    readConfiguration(hostRef).then(setConfiguration).catch(failed);
  }, [hostRef]);

  return (
    <>
      <Bar back="Back" onBack={onBack} />
      <h2>{status?.deviceName ?? "This computer"}</h2>
      <Trouble problem={problem} />
      {status ? <p className="hint">Maris {status.version}</p> : null}

      <h2>Devices</h2>
      {!devices ? <p className="hint">Reading…</p> : devices.bridges.length === 0 ? <p className="hint">No Bridge on this computer.</p> : (
        <ul className="list">
          {devices.bridges.map((bridge) => {
            // Its devices by name: as pairing proved them, else as the desk names them.
            const shareNames = [...new Set(bridge.shares.map((share) => share.deviceLabel))];
            const names = bridge.pairedDevices.length
              ? bridge.pairedDevices.map((device) => device.label)
              : bridge.peerDeviceName
                ? [bridge.peerDeviceName]
                : shareNames.length
                  ? shareNames
                  : [bridge.pairingState === "awaiting_peer" ? "Waiting for a device to join" : "A paired device"];
            return (
              <li key={bridge.bridgeId}>
                <div className="row">
                  <span className="stack">
                    <span className="title">{names.join(", ")}</span>
                    <span className="meta">
                      {bridge.peerConnected ? "Connected" : "Not connected"}
                      {bridge.shares.length ? ` · sees ${bridge.shares.map((share) => share.label).join(", ")} from here` : ""}
                      {bridge.fullAccess.grant ? " · Full Access given" : ""}
                      {bridge.developerTerminals.length ? ` · ${bridge.developerTerminals.length} terminal(s) open` : ""}
                    </span>
                  </span>
                </div>
                {bridge.pairedDevices.map((device) => (
                  <button key={device.hostRef} type="button" className="row" onClick={() => onShared(bridge.bridgeId, device.hostRef, device.label)}>
                    <span className="title">What {device.label} shares here</span>
                    <span className="meta">Open</span>
                  </button>
                ))}
              </li>
            );
          })}
        </ul>
      )}
      {devices && devices.trustedDevices.length > 0 ? (
        <>
          <h2>Trusted devices</h2>
          <ul className="list">
            {devices.trustedDevices.map((device) => (
              <li key={device.displayFingerprint}>
                <div className="row">
                  <span className="stack">
                    <span className="title">{device.label}</span>
                    <span className="meta">{device.displayFingerprint}</span>
                  </span>
                  <span className="meta">{device.revoked ? "Revoked" : "Trusted"}</span>
                </div>
              </li>
            ))}
          </ul>
        </>
      ) : null}
      {devices && devices.companions.length > 0 ? (
        <>
          <h2>Phones</h2>
          <ul className="list">
            {devices.companions.map((phone, index) => (
              <li key={index}>
                <div className="row">
                  <span className="title">{phone.deviceName}</span>
                  <span className="meta">{phone.companion ? (phone.signedIn ? "Signed in" : "Companion") : "Paired"}</span>
                </div>
              </li>
            ))}
          </ul>
        </>
      ) : null}

      <h2>How runs start</h2>
      {!configuration ? <p className="hint">Reading…</p> : (
        <ul className="list">
          {configuration.agents
            // The desk lists an Agent's ways of running separately; by name once here.
            .filter((agent, index, all) => all.findIndex((other) => other.displayName === agent.displayName) === index)
            .map((agent) => (
            <li key={agent.agentId}>
              <div className="row">
                <span className="title">{agent.displayName}</span>
                <span className="meta">{agent.state === "available" ? "Available" : agent.state}</span>
              </div>
            </li>
          ))}
          <li>
            <div className="row">
              <span className="title">Across the internet</span>
              <span className="meta">{yes(configuration.internet.enabled)}</span>
            </div>
          </li>
          <li>
            <div className="row">
              <span className="title">Notifications at the desk</span>
              <span className="meta">{yes(configuration.notifications.local)}{configuration.notifications.program ? ` · ${configuration.notifications.program}` : ""}</span>
            </div>
          </li>
          {configuration.codexNetworkFolders.length > 0 ? (
            <li>
              <div className="row">
                <span className="title">Codex may use the network in</span>
                <span className="meta">{configuration.codexNetworkFolders.length} folder(s)</span>
              </div>
            </li>
          ) : null}
        </ul>
      )}
    </>
  );
}
