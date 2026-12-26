import { QuotaReminder } from "../../src/lib/QuotaReminder";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  acceptRequest,
  agentName,
  attention,
  decide,
  denyRequest,
  fetchShared,
  findItem,
  forgetHost,
  giveUpGrant,
  here,
  listMovements,
  listPlaces,
  listSessions,
  listShared,
  onHostEvent,
  onLink,
  onPhoneChanged,
  pairHost,
  phoneStatus,
  problemOf,
  scanCode,
  carriesCode,
  sendFile,
  shareText,
  stopTask,
  takeLink,
  task as readTask,
  taskStatus,
  turnOffPush,
  turnOnPush,
  reconnectHost,
  unlockHost,
  type Attention,
  type OpenLink,
  type AttentionItem,
  type DecisionReview,
  type HostSummary,
  type Paired,
  type PhoneStatus,
  type Place,
  type PlaceChoice,
  type PlaceRef,
  type Fetched,
  type Problem,
  type SessionEntry,
  type SharedItem,
  type Task,
} from "./core";
import "./styles.css";
import { nativeDecisionUnavailableCopy } from "../../src/lib/nativeDecisions";
import { ago, statusName } from "./words";
import {
  ComputerScreen,
  HandoffScreen,
  MovementsScreen,
  NewConversationScreen,
  SessionScreen,
  SharedScreen,
  type Draft,
  type SessionLike,
} from "./work";

type Screen = { name: "hosts" } | { name: "pair" } | { name: "notifications" } | { name: "host"; hostRef: string };

/**
 * The Companion: the computers this phone works with, what needs the user
 * there, and sharing. The phone directs; each computer checks and acts.
 */
export function App() {
  const [status, setStatus] = useState<PhoneStatus | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [screen, setScreen] = useState<Screen>({ name: "hosts" });
  /** A tapped notification or link, until its computer is unlocked and the item opened. */
  const [opening, setOpening] = useState<OpenLink | null>(null);

  const refresh = useCallback(() => {
    phoneStatus()
      .then((next) => {
        // Two paired machines can report the same display name. Keep the
        // same distinguishing suffix on overview rows and the Host screen.
        const hosts = next.hosts.map(host => next.hosts.some(other =>
          other.hostRef !== host.hostRef && other.name === host.name)
          ? { ...host, name: `${host.name} · ${host.hostRef.slice(-8)}` }
          : host);
        setStatus({ ...next, hosts });
        setProblem(null);
      })
      .catch((reason) => setProblem(problemOf(reason)));
  }, []);

  useEffect(refresh, [refresh]);
  const [selected, setSelected] = useState<{ hostRef: string; taskId: string } | null>(null);
  const [offline, setOffline] = useState<string[]>([]);
  useEffect(() => {
    const stop = onHostEvent(event => {
      if (event.kind === "closed") refresh();
    });
    return () => void stop.then(remove => remove());
  }, [refresh]);
  const lost = JSON.stringify(status?.hosts.filter(h => !h.connected && !h.resuming).map(h => h.hostRef) ?? []);
  useEffect(() => {
    let active = true;
    let timer: number;
    const reconnect = async () => {
      await Promise.allSettled((JSON.parse(lost) as string[]).map(async ref => {
        if (!active || document.hidden) return;
        try {
          await reconnectHost(ref);
          if (active) { setOffline(old => old.filter(id => id !== ref)); refresh(); }
        } catch {
          if (active) setOffline(old => old.includes(ref) ? old : [...old, ref]);
        }
      }));
      if (active) timer = window.setTimeout(reconnect, 30000);
    };
    if (lost !== "[]") void reconnect();
    return () => { active = false; window.clearTimeout(timer); };
  }, [lost, refresh]);

  // A tapped notification or a maris:// link opens its computer, and the
  // item once that computer is unlocked.
  useEffect(() => {
    const take = () => {
      if (document.visibilityState !== "visible") return;
      takeLink()
        .then((link) => {
          if (!link) return;
          setSelected(null);
          setOpening(link);
          setScreen({ name: "host", hostRef: link.hostRef });
        })
        .catch(() => undefined);
    };
    take();
    document.addEventListener("visibilitychange", take);
    const stop = onLink(take);
    return () => {
      document.removeEventListener("visibilitychange", take);
      void stop.then((unlisten) => unlisten());
    };
  }, []);

  // The phone closes its links in the background and opens them again when
  // the app comes back (or ends the app session after five minutes away).
  useEffect(() => {
    const stop = onPhoneChanged(refresh);
    return () => void stop.then((unlisten) => unlisten());
  }, [refresh]);

  const host = screen.name === "host" ? status?.hosts.find((item) => item.hostRef === screen.hostRef) : undefined;

  return (
    <main className="app">
      {problem && !status ? <p className="problem" role="alert">{problem.message}</p> : null}
      {screen.name === "hosts" && status ? (
        <HostsScreen
          status={status}
          onPair={() => setScreen({ name: "pair" })}
          offline={offline}
          onOpen={(hostRef, taskId) => {
            setOpening(null);
            setSelected(taskId ? { hostRef, taskId } : null);
            setScreen({ name: "host", hostRef });
          }}
          onNotifications={() => setScreen({ name: "notifications" })}
        />
      ) : null}
      {screen.name === "notifications" && status ? (
        <NotificationsScreen status={status} onChanged={refresh} onBack={() => setScreen({ name: "hosts" })} />
      ) : null}
      {screen.name === "pair" && status ? (
        <PairScreen
          fingerprint={status.fingerprint ?? ""}
          onBack={() => {
            refresh();
            setScreen({ name: "hosts" });
          }}
          onPaired={(paired) => {
            refresh();
            setScreen({ name: "host", hostRef: paired.hostRef });
          }}
        />
      ) : null}
      {screen.name === "host" && host ? (
        <HostScreen
          key={host.hostRef}
          initialTask={selected?.hostRef === host.hostRef ? selected.taskId : undefined}
          host={host}
          fingerprint={status?.fingerprint ?? ""}
          opening={opening?.hostRef === host.hostRef ? opening.collapseId : null}
          onOpened={() => setOpening(null)}
          onChanged={refresh}
          onBack={() => {
            refresh();
            setScreen({ name: "hosts" });
          }}
        />
      ) : null}
      {screen.name === "host" && status && !host ? (
        <section>
          <header className="bar">
            <button type="button" className="link" onClick={() => setScreen({ name: "hosts" })}>Computers</button>
            <h1>Maris</h1>
            <span />
          </header>
          <p className="problem" role="alert">This phone is no longer paired with that computer.</p>
        </section>
      ) : null}
    </main>
  );
}

function HostsScreen({
  status,
  onPair,
  offline,
  onOpen,
  onNotifications,
}: {
  status: PhoneStatus;
  onPair: () => void;
  offline: string[];
  onOpen: (hostRef: string, taskId?: string) => void;
  onNotifications: () => void;
}) {
  return (
    <section>
      <header className="bar">
        <span />
        <h1>Maris</h1>
        <button type="button" className="link" onClick={onPair}>Pair</button>
      </header>
      {status.hosts.length === 0 ? (
        <div className="empty">
          <p>Pair this phone with a computer that runs Maris. On the computer, open Settings → Devices &amp; trust → Companions and choose Pair a phone.</p>
          <button type="button" className="primary" onClick={onPair}>Pair a computer</button>
        </div>
      ) : (
        <ul className="list">
          {status.hosts.map((host) => (
            <li key={host.hostRef}>
              <button type="button" className="row" onClick={() => onOpen(host.hostRef)}>
                <span className="title">{host.name}</span>
                <span className="meta">{host.unlocked ? "Unlocked" : host.resuming ? "Reconnecting…" : host.connected ? "Connected · unlock to sync" : offline.includes(host.hostRef) ? "Unreachable · retrying" : "Reconnecting…"}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <Overview hosts={status.hosts} onOpen={onOpen} />
      {status.hosts.length > 0 ? (
        <ul className="list">
          <li>
            <button type="button" className="row" onClick={onNotifications}>
              <span className="title">Notifications</span>
              <span className="meta">{status.push ? "On" : "Off"}</span>
            </button>
          </li>
        </ul>
      ) : null}
      <footer className="foot">
        {status.fingerprint ? <span>This phone's key {status.fingerprint}</span> : null}
        {status.keyProblem ? <span className="warn">{status.keyProblem}</span> : null}
        {status.softwareKey ? <span className="warn">Simulator key: not in the Secure Enclave.</span> : null}
      </footer>
    </section>
  );
}

/** The relay Maris runs (D3); another can be named instead. */
const MARIS_RELAY = "https://maris-push-relay-582672403005.us-central1.run.app";

/**
 * Notifications through a push relay (§7.5). The relay forwards what a
 * computer sealed for this phone and cannot read it; without one the app
 * still reads everything whenever it opens.
 */
function NotificationsScreen({ status, onChanged, onBack }: { status: PhoneStatus; onChanged: () => void; onBack: () => void }) {
  const [relay, setRelay] = useState(status.push?.relayUrl ?? MARIS_RELAY);
  const [other, setOther] = useState(status.push ? status.push.relayUrl !== MARIS_RELAY : false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [notes, setNotes] = useState<string[]>([]);
  const name = (hostRef: string) => status.hosts.find((host) => host.hostRef === hostRef)?.name ?? "A computer";

  const turnOn = () => {
    setBusy(true);
    setProblem(null);
    setNotes([]);
    turnOnPush(relay)
      .then((answer) => setNotes(answer.problems.map((found) => `${name(found.hostRef)} could not be told yet: ${found.message}`)))
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => {
        setBusy(false);
        onChanged();
      });
  };

  const turnOff = () => {
    setBusy(true);
    setProblem(null);
    turnOffPush()
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => {
        setBusy(false);
        setNotes([]);
        onChanged();
      });
  };

  const waiting = status.push ? status.hosts.filter((host) => !status.push!.told.includes(host.hostRef)) : [];

  return (
    <section>
      <header className="bar">
        <button type="button" className="link" onClick={onBack}>Back</button>
        <h1>Notifications</h1>
        <span />
      </header>
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          turnOn();
        }}
      >
        <p className="hint">
          A computer tells this phone when something needs it through Maris's relay. The relay passes on what the computer sealed for this phone;
          it cannot read it. With notifications off, Maris reads everything when you open it.
        </p>
        {other ? (
          <label>
            Relay
            <input value={relay} onChange={(event) => setRelay(event.target.value)} placeholder="https://relay.example" inputMode="url" autoCapitalize="off" autoCorrect="off" spellCheck={false} />
          </label>
        ) : null}
        {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
        {notes.map((note) => (
          <p key={note} className="hint">{note}</p>
        ))}
        <button type="submit" className="primary" disabled={busy || !relay.trim()}>
          {busy ? "Turning on…" : status.push ? (status.push.relayUrl === relay.trim() ? "Tell the computers again" : "Use this relay") : "Turn on"}
        </button>
        <button
          type="button"
          className="link"
          onClick={() => {
            setOther(!other);
            setRelay(other ? MARIS_RELAY : status.push?.relayUrl === MARIS_RELAY ? "" : (status.push?.relayUrl ?? ""));
          }}
        >
          {other ? "Use Maris's relay" : "Use another relay"}
        </button>
        {status.push ? (
          <>
            <p className="hint">
              On through {status.push.relayUrl === MARIS_RELAY ? "Maris's relay" : status.push.relayUrl}.
              {waiting.length ? ` ${waiting.map((host) => host.name).join(", ")} will be told when you next unlock ${waiting.length === 1 ? "it" : "them"}.` : ""}
            </p>
            <button type="button" className="quiet" disabled={busy} onClick={turnOff}>Turn off</button>
          </>
        ) : null}
      </form>
    </section>
  );
}

function PairScreen({ fingerprint, onBack, onPaired }: { fingerprint: string; onBack: () => void; onPaired: (paired: Paired) => void }) {
  const [ticket, setTicket] = useState("");
  const [code, setCode] = useState("");
  const [label, setLabel] = useState("iPhone");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  // A pasted ticket without the code needs it typed; a scan carries it.
  const needsCode = ticket.trim() !== "" && !carriesCode(ticket);

  const pair = (text: string, typed: string) => {
    setBusy(true);
    setProblem(null);
    pairHost(text, typed, label)
      .then(onPaired)
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <section>
      <header className="bar">
        <button type="button" className="link" onClick={onBack}>Back</button>
        <h1>Pair a computer</h1>
        <span />
      </header>
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          pair(ticket, code);
        }}
      >
        <label>
          This phone's name there
          <input value={label} onChange={(event) => setLabel(event.target.value)} maxLength={64} />
        </label>
        <button
          type="button"
          className="primary"
          disabled={busy}
          onClick={() => {
            setProblem(null);
            scanCode()
              .then((text) => (carriesCode(text) ? pair(text, "") : setTicket(text)))
              .catch((reason) => {
                const found = problemOf(reason);
                if (found.message !== "Cancelled.") setProblem(found);
              });
          }}
        >
          {busy ? "Pairing…" : "Scan the code"}
        </button>
        <p className="hint">On the computer: Settings, Devices &amp; trust, Companions, Pair a phone. Scanning its code pairs this phone.</p>
        <label>
          Or paste the ticket
          <textarea value={ticket} onChange={(event) => {
              setTicket(event.target.value);
              setProblem(null);
            }} rows={3} placeholder="maris-pair:…" autoCapitalize="off" autoCorrect="off" spellCheck={false} />
        </label>
        {needsCode ? (
          <label>
            Code shown on the computer
            <input value={code} onChange={(event) => setCode(event.target.value)} inputMode="numeric" autoCorrect="off" />
          </label>
        ) : null}
        {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
        {ticket.trim() ? <button type="submit" className="primary" disabled={busy || (needsCode && !code.trim())}>{busy ? "Pairing…" : "Pair"}</button> : null}
        <p className="hint">
          The computer then asks its user to make this phone its Companion. They should see this key: <strong>{fingerprint}</strong>
        </p>
      </form>
    </section>
  );
}

type View =
  | { name: "home" }
  | { name: "approval"; item: AttentionItem; back?: () => void }
  | { name: "request"; item: AttentionItem }
  | { name: "conversations" }
  | { name: "session"; place: PlaceRef; session: SessionLike; back: View }
  | { name: "new"; start?: PlaceChoice; draft?: Draft; back: View }
  | { name: "task"; taskId: string; back?: View }
  | { name: "computer" }
  | { name: "shared"; bridgeId: string; deviceHostRef: string; label: string }
  | { name: "movements" }
  | { name: "handoff" };

function HostScreen({
  initialTask,
  host,
  fingerprint,
  opening,
  onOpened,
  onChanged,
  onBack,
}: {
  initialTask?: string;
  host: HostSummary;
  fingerprint: string;
  /** The collapse id of an item a notification or link opens, once unlocked. */
  opening: string | null;
  onOpened: () => void;
  onChanged: () => void;
  onBack: () => void;
}) {
  const [problem, setProblem] = useState<Problem | null>(null);
  const [busy, setBusy] = useState(false);
  const [needs, setNeeds] = useState<Attention | null>(null);
  const [shared, setShared] = useState<SharedItem[]>([]);
  const [view, setView] = useState<View>(initialTask ? { name: "task", taskId: initialTask } : { name: "home" });
  const [changes, setChanges] = useState(0);
  const [receipt, setReceipt] = useState<string | null>(null);
  const [unresolved, setUnresolved] = useState(0);
  const [leaving, setLeaving] = useState(false);
  const [unreached, setUnreached] = useState(false);
  const hostRef = host.hostRef;
  // Opening something by hand drops a message about what was there before.
  const go = (next: View) => {
    setProblem(null);
    setReceipt(null);
    setView(next);
  };
  const home = () => {
    go({ name: "home" });
    read();
  };

  const read = useCallback(() => {
    if (!host.unlocked) return;
    attention(hostRef).then(setNeeds).catch((reason) => setProblem(problemOf(reason)));
    listShared(hostRef).then((list) => setShared(list.items)).catch((reason) => setProblem(problemOf(reason)));
    listMovements(hostRef).then((list) => setUnresolved(list.movements.length)).catch(() => setUnresolved(0));
  }, [host.unlocked, hostRef]);

  useEffect(read, [read]);

  // Opens the item a notification or link named, once this computer is
  // unlocked; an item that is gone leaves the home view and says so.
  useEffect(() => {
    if (!opening || !host.unlocked) return;
    onOpened();
    findItem(hostRef, opening)
      .then((found) => {
        setProblem(found ? null : { code: "phone_item_gone", message: "That is no longer waiting here." });
        if (!found) setView({ name: "home" });
        else if (found.kind === "attention" && found.item.kind === "request") setView({ name: "request", item: found.item });
        else if (found.kind === "attention" && found.item.kind === "approval") setView({ name: "approval", item: found.item });
        else if (found.kind === "attention") setView({ name: "task", taskId: found.item.taskId });
        else setView({ name: "home" });
      })
      .catch((reason) => setProblem(problemOf(reason)));
  }, [opening, host.unlocked, hostRef, onOpened]);

  const readRef = useRef(read);
  readRef.current = read;
  useEffect(() => {
    const stop = onHostEvent((event) => {
      if (event.hostRef !== hostRef) return;
      if (event.kind === "closed") onChanged();
      else {
        readRef.current();
        setChanges((count) => count + 1);
      }
    });
    return () => void stop.then((unlisten) => unlisten());
  }, [hostRef, onChanged]);

  const unlock = () => {
    setBusy(true);
    setProblem(null);
    setLeaving(false);
    unlockHost(hostRef)
      .then((unlocked) => {
        if (unlocked.pushProblem) setProblem({ code: "phone_push", message: `Notifications from ${host.name} are not on yet: ${unlocked.pushProblem}` });
        onChanged();
      })
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <section>
      {["home", "approval", "request"].includes(view.name) || !host.unlocked ? (
        <header className="bar">
          <button type="button" className="link" onClick={onBack}>Computers</button>
          <h1>{host.name}</h1>
          <span />
        </header>
      ) : null}
      {problem ? (
        <p className="problem" role="alert">
          {problem.code === "companion_grant_inactive"
            ? `${host.name} has not made this phone its Companion yet. On the computer, grant it after checking this key: ${fingerprint}.`
            : problem.message}
        </p>
      ) : null}
      {host.unlocked && receipt && <p className="hint" role="status">{receipt}</p>}
      {!host.unlocked ? (
        <div className="empty">
          {!host.connected && <p className="hint">Trying to reach {host.name}… Check the network and that Maris is open there.</p>}
          {opening ? <p className="hint">Unlock to see what needs you.</p> : null}
          <button type="button" className="primary" disabled={busy || host.resuming} onClick={unlock}>
            {host.resuming ? "Reconnecting…" : busy ? "Unlocking…" : "Unlock"}
          </button>
          {leaving ? <p className="hint">This phone forgets {host.name}. Unlock first to also stop being its Companion; otherwise it lists this phone until it is removed there.</p> : null}
          <button
            type="button"
            className="quiet"
            onClick={() => (leaving ? void forgetHost(hostRef).then(onBack) : setLeaving(true))}
          >
            {leaving ? "Forget it here" : "Forget this computer"}
          </button>
        </div>
      ) : view.name === "approval" ? (
        <ApprovalScreen hostRef={hostRef} item={view.item} onDone={view.back ?? home} onAnswered={(answer) => {
          (view.back ?? home)();
          setReceipt(answer === "deny"
            ? `You denied this ${view.item.agent} request. The Agent may continue.`
            : `You approved this ${view.item.agent} request once. Check the result when the turn ends.`);
        }} />
      ) : view.name === "request" ? (
        <RequestScreen hostRef={hostRef} item={view.item} onDone={home} onTask={(taskId) => go({ name: "task", taskId })} />
      ) : view.name === "conversations" ? (
        <ConversationsScreen
          hostRef={hostRef}
          changes={changes}
          onBack={home}
          onOpen={(entry) => go({ name: "session", place: here(entry.placeId!), session: entry.session, back: view })}
          onNew={() => go({ name: "new", back: view })}
          onTask={(taskId) => go({ name: "task", taskId, back: view })}
        />
      ) : view.name === "session" ? (
        <SessionScreen
          hostRef={hostRef}
          place={view.place}
          session={view.session}
          changes={changes}
          backLabel="Back"
          onBack={() => go(view.back)}
          onTask={(taskId) => go({ name: "task", taskId, back: view })}
          onDraft={(draft) => go({ name: "new", draft, back: view })}
        />
      ) : view.name === "new" ? (
        <NewConversationScreen
          hostRef={hostRef}
          start={view.start}
          draft={view.draft}
          onBack={() => go(view.back)}
          onTask={(taskId) => go({ name: "task", taskId, back: { name: "conversations" } })}
        />
      ) : view.name === "task" ? (
        <TaskScreen
          hostRef={hostRef}
          taskId={view.taskId}
          onRecovery={() => go({ name: "movements" })}
          changes={changes}
          onBack={() => (view.back ? go(view.back) : go({ name: "conversations" }))}
          onSession={(entry) => go({ name: "session", place: here(entry.placeId!), session: entry.session, back: view.back?.name === "session" ? view.back.back : view.back ?? { name: "conversations" } })}
          onApproval={(item) => go({ name: "approval", item, back: () => go(view) })}
        />
      ) : view.name === "computer" ? (
        <ComputerScreen
          hostRef={hostRef}
          onBack={home}
          onShared={(bridgeId, deviceHostRef, label) => go({ name: "shared", bridgeId, deviceHostRef, label })}
        />
      ) : view.name === "shared" ? (
        <SharedScreen
          hostRef={hostRef}
          bridgeId={view.bridgeId}
          deviceHostRef={view.deviceHostRef}
          label={view.label}
          onBack={() => go({ name: "computer" })}
          onSession={(place, session) => go({ name: "session", place, session, back: view })}
          onStart={(start) => go({ name: "new", start, back: view })}
        />
      ) : view.name === "movements" ? (
        <MovementsScreen
          hostRef={hostRef}
          changes={changes}
          onBack={home}
          onHandoff={() => go({ name: "handoff" })}
          onTask={(taskId) => go({ name: "task", taskId, back: view })}
        />
      ) : view.name === "handoff" ? (
        <HandoffScreen hostRef={hostRef} onBack={() => go({ name: "movements" })} onTask={(taskId) => go({ name: "task", taskId, back: { name: "movements" } })} />
      ) : (
        <>
          <NeedsYou
            needs={needs}
            onOpen={(item) => go(item.kind === "request" ? { name: "request", item } : item.kind === "approval" ? { name: "approval", item } : { name: "task", taskId: item.taskId })}
          />
          <h2>Conversations</h2>
          <ul className="list">
            <li>
              <button type="button" className="row" onClick={() => go({ name: "conversations" })}>
                <span className="title">The Agents' sessions on {host.name}</span>
                <span className="meta">Open</span>
              </button>
            </li>
            <li>
              <button type="button" className="row" onClick={() => go({ name: "movements" })}>
                <span className="title">Handoffs and recovery</span>
                <span className="meta">{unresolved ? `${unresolved} to resolve` : "Open"}</span>
              </button>
            </li>
            <li>
              <button type="button" className="row" onClick={() => go({ name: "computer" })}>
                <span className="title">This computer and its devices</span>
                <span className="meta">Open</span>
              </button>
            </li>
          </ul>
          <Share hostRef={hostRef} items={shared} onShared={read} />
          <div className="foot">
            {leaving ? <p>This phone stops being {host.name}'s Companion and forgets it. To use it again, pair it there again.</p> : null}
            <button
              type="button"
              className="quiet"
              onClick={() => {
                if (!leaving) return setLeaving(true);
                giveUpGrant(hostRef)
                  .then(() => forgetHost(hostRef))
                  .then(onBack)
                  .catch((reason) => {
                    setLeaving(false);
                    setUnreached(true);
                    setProblem(problemOf(reason));
                  });
              }}
            >
              {leaving ? "Stop and forget it" : "Forget this computer"}
            </button>
            {unreached ? (
              <>
                <p>The computer could not be told. Forgetting it here only leaves this phone listed there until it is removed on the computer.</p>
                <button type="button" className="quiet" onClick={() => void forgetHost(hostRef).then(onBack)}>
                  Forget it here only
                </button>
              </>
            ) : null}
          </div>
        </>
      )}
    </section>
  );
}

function describe(item: AttentionItem): string {
  const line = describeLine(item);
  return line.charAt(0).toUpperCase() + line.slice(1);
}

function describeLine(item: AttentionItem): string {
  const where = item.place ? ` in ${item.place}` : "";
  switch (item.kind) {
    case "approval":
      return `${item.agent} waits for your approval${where}`;
    case "request":
      return `${item.fromDevice ?? "Another device"} asks to run ${item.agent}${where}`;
    case "waiting": return `${item.agent} is waiting${where} · check its own client`;
    case "finished":
      return `${item.agent} finished${where}`;
    case "failed":
      return `${item.agent} failed${where}`;
    default:
      return `${item.agent}: outcome unknown${where}`;
  }
}

function NeedsYou({ needs, onOpen }: { needs: Attention | null; onOpen: (item: AttentionItem) => void }) {
  return (
    <>
      <h2>Needs you</h2>
      {!needs ? <p className="hint">Reading…</p> : needs.items.length === 0 ? <p className="hint">Nothing needs you here.</p> : (
        <ul className="list">
          {needs.items.map((item) => (
            <li key={item.id}>
              {item.kind === "approval" || item.kind === "request" ? (
                <button type="button" className="row" onClick={() => onOpen(item)}>
                  <span className="title">{describe(item)}</span>
                  <span className="meta">Review</span>
                </button>
              ) : (
                <button type="button" className="row" onClick={() => onOpen(item)}>
                  <span className="title">{describe(item)}</span>
                  {item.leftoverCommands ? <span className="meta">{item.leftoverCommands} command(s) may still run</span> : null}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** One approval, shown exactly as the Agent asked; the answer names what was shown. */
function ApprovalScreen({ hostRef, item, onDone, onAnswered }: { hostRef: string; item: AttentionItem; onDone: () => void; onAnswered: (answer: "approve_once" | "deny") => void }) {
  const [reviews, setReviews] = useState<DecisionReview[] | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    taskStatus(hostRef, item.taskId)
      .then((status) => setReviews(status.status.nativeDecisions.filter((review) => review.state === "pending")))
      .catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef, item.taskId]);

  const answer = (review: DecisionReview, decision: "approve_once" | "deny") => {
    setBusy(true);
    decide(hostRef, item, review, decision)
      .then(() => onAnswered(decision))
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <>
      <h2>{describe(item)}</h2>
      {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
      {!reviews ? <p className="hint">Reading…</p> : reviews.length === 0 ? <p className="hint">Nothing waits any more.</p> : null}
      {reviews?.map((review) => (
        <div key={review.reviewRef} className="card">
          {review.content?.command ? <pre className="code">{review.content.command}</pre> : null}
          {review.content?.cwd ? <p className="meta">in {review.content.cwd}</p> : null}
          {review.content?.reason ? <p>{review.content.reason}</p> : null}
          {review.content?.networkHost ? <p>Network access to {review.content.networkHost}</p> : null}
          {review.content?.fileChanges?.map((change) => (
            <details key={change.path}>
              <summary>{change.change} {change.path}{change.moveTo ? ` → ${change.moveTo}` : ""}</summary>
              <pre className="code">{change.diff}</pre>
            </details>
          ))}
          {review.unavailableReason ? <p className="hint">{nativeDecisionUnavailableCopy(review.unavailableReason)}{!review.canAccept && !review.canDecline && " Go back to check the run or stop it."}</p> : null}
          <div className="actions">
            <button type="button" className="quiet" disabled={busy || !review.canDecline} onClick={() => answer(review, "deny")}>Deny</button>
            <button type="button" className="primary" disabled={busy || !review.canAccept} onClick={() => answer(review, "approve_once")}>Approve once</button>
          </div>
        </div>
      ))}
      <button type="button" className="link" onClick={onDone}>Back</button>
    </>
  );
}

function Share({ hostRef, items, onShared }: { hostRef: string; items: SharedItem[]; onShared: () => void }) {
  const [text, setText] = useState("");
  const [copy, setCopy] = useState(true);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [sent, setSent] = useState<string | null>(null);
  const waiting = items.filter((item) => item.direction === "to_phone");

  // A photo or file, chosen from the phone; an image also goes on the
  // computer's clipboard when asked.
  const sendPicked = (file: File | undefined) => {
    if (!file) return;
    setBusy(true);
    setProblem(null);
    setSent(null);
    sendFile(hostRef, file, copy)
      .then((answer) => {
        setSent(
          answer.copyProblem
            ? `${file.name || "The photo"} is in the computer's Inbox. ${answer.copyProblem}`
            : answer.copied
              ? `${file.name || "The photo"} is in the computer's Inbox and on its clipboard.`
              : `${file.name || "The photo"} is in the computer's Inbox.`
        );
        onShared();
      })
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  const send = () => {
    setBusy(true);
    setProblem(null);
    setSent(null);
    shareText(hostRef, text, copy)
      .then((answer) => {
        setSent(answer.copyProblem
          ? `Text received. It could not be copied. ${answer.copyProblem}`
          : answer.copied ? "Text received and copied on the computer." : "Text received on the computer.");
        setText("");
        onShared();
      })
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  const open = (item: SharedItem) => {
    setBusy(true);
    setFetched(null);
    setProblem(null);
    fetchShared(hostRef, item.itemId)
      .then((answer) => {
        setFetched(answer);
        onShared();
      })
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <>
      <h2>Share</h2>
      {busy && <p role="status">Transferring…</p>}
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        <textarea disabled={busy} value={text} onChange={(event) => { setSent(null); setText(event.target.value); }} rows={3} placeholder="Text for the computer" />
        <label className="check">
          <input type="checkbox" checked={copy} onChange={(event) => setCopy(event.target.checked)} />
          Also copy it there
        </label>
        {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
        <button type="submit" className="primary" disabled={busy || !text.trim()}>Send</button>
        <label className={`button quiet${busy ? " disabled" : ""}`}>
          Send a photo or file
          <input
            type="file"
            hidden
            disabled={busy}
            onChange={(event) => {
              sendPicked(event.target.files?.[0]);
              event.target.value = "";
            }}
          />
        </label>
        {sent ? <p className="hint" role="status">{sent}</p> : null}
      </form>
      {waiting.length > 0 ? (
        <ul className="list">
          {waiting.map((item) => (
            <li key={item.itemId}>
              <button type="button" className="row" disabled={busy} onClick={() => open(item)}>
                <span className="title">{item.kind === "text" ? "Text" : item.name ?? "A file"} from the computer</span>
                <span className="meta">{item.fetchedAt ? "Opened" : "New"}</span>
              </button>
            </li>
          ))}
        </ul>
      ) : null}
      {fetched?.text !== undefined ? <pre className="card code">{fetched.text}</pre> : null}
      {fetched?.savedAs ? (
        <div className="card">
          {fetched.picture ? <img className="picture" src={fetched.picture} alt={fetched.item.name ?? "From the computer"} /> : null}
          <p className="hint">Saved as {fetched.savedAs} in Files, under On My iPhone › Maris.</p>
        </div>
      ) : null}
    </>
  );
}

/** Another device asks to run an Agent here. Accepting is Direct: the computer may ask for Face ID. */
function RequestScreen({ hostRef, item, onDone, onTask }: { hostRef: string; item: AttentionItem; onDone: () => void; onTask: (taskId: string) => void }) {
  const [problem, setProblem] = useState<Problem | null>(null);
  const [busy, setBusy] = useState(false);
  const left = item.expiresAt ? Math.max(0, Math.round((item.expiresAt * 1000 - Date.now()) / 60000)) : null;

  const answer = (accept: boolean) => {
    setBusy(true);
    setProblem(null);
    (accept ? acceptRequest(hostRef, item).then((started) => onTask(started.status.taskId)) : denyRequest(hostRef, item).then(onDone))
      .catch((reason) => {
        const found = problemOf(reason);
        // What the phone showed is no longer what waits: back to the list as it is now.
        if (found.code === "companion_state_moved") onDone();
        else setProblem(found);
      })
      .finally(() => setBusy(false));
  };

  return (
    <>
      <h2>A request</h2>
      <div className="card">
        <p>{describe(item)}.</p>
        <p className="meta">The Agent runs on this computer, in that folder, with what it allows.{left !== null ? ` The request ends in ${left} min.` : ""}</p>
        {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
        <div className="actions">
          <button type="button" className="quiet" disabled={busy} onClick={() => answer(false)}>Deny</button>
          <button type="button" className="primary" disabled={busy} onClick={() => answer(true)}>Accept</button>
        </div>
      </div>
      <button type="button" className="link" onClick={onDone}>Back</button>
    </>
  );
}

/** The Agents' sessions in this computer's folders, newest first. */
function ConversationsScreen({
  hostRef,
  changes,
  onBack,
  onOpen,
  onNew,
  onTask,
}: {
  hostRef: string;
  changes: number;
  onBack: () => void;
  onOpen: (entry: SessionEntry) => void;
  onNew: () => void;
  onTask: (taskId: string) => void;
}) {
  const [entries, setEntries] = useState<SessionEntry[] | null>(null);
  const [running, setRunning] = useState<{ taskId: string; title: string; meta: string }[]>([]);
  const [places, setPlaces] = useState<Place[]>([]);
  const [unavailable, setUnavailable] = useState<string[]>([]);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    listPlaces(hostRef).then((answer) => setPlaces(answer.places)).catch((reason) => setProblem(problemOf(reason)));
    listSessions(hostRef)
      .then((answer) => {
        setEntries(answer.sessions.filter((entry) => entry.placeId));
        setRunning([
          ...answer.runs.map((run) => ({ taskId: run.taskId, title: `${run.agent} in ${run.place}`, meta: "Started here" })),
          ...answer.hostedRuns.map((run) => ({ taskId: run.taskId, title: `${agentName(run.agentId)} in ${run.place}`, meta: `Asked by ${run.deviceName}` })),
          ...answer.remoteRuns.map((run) => ({ taskId: run.taskId, title: `${agentName(run.agentId)} in ${run.place}`, meta: `On ${run.deviceName}` })),
        ]);
        setUnavailable(answer.unavailable.map((place) => `${place.name}: ${place.reason}`));
      })
      .catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef, changes]);

  const placeName = (placeId: string | null) => places.find((place) => place.placeId === placeId)?.name ?? "";

  return (
    <>
      <div className="bar">
        <button type="button" className="link" onClick={onBack}>Back</button>
        <span />
        <button type="button" className="link" onClick={onNew}>New</button>
      </div>
      {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
      {running.length > 0 ? (
        <>
          <h2>Running now</h2>
          <ul className="list">
            {running.map((run) => (
              <li key={run.taskId}>
                <button type="button" className="row" onClick={() => onTask(run.taskId)}>
                  <span className="stack">
                    <span className="title">{run.title}</span>
                    <span className="meta">{run.meta}</span>
                  </span>
                  <span className="meta">Open</span>
                </button>
              </li>
            ))}
          </ul>
          <h2>Sessions</h2>
        </>
      ) : null}
      {!entries ? <p className="hint">Reading…</p> : entries.length === 0 ? (
        <p className="hint">No sessions in this computer's folders yet. Start one with New.</p>
      ) : (
        <ul className="list">
          {entries.map((entry) => (
            <li key={`${entry.session.provider}:${entry.session.sessionId}`}>
              <button type="button" className="row" onClick={() => onOpen(entry)}>
                <span className="stack">
                  <span className="title">{entry.session.title || "Untitled session"}</span>
                  <span className="meta">{agentName(entry.session.provider)} · {placeName(entry.placeId)}</span>
                </span>
                <span className="meta">{statusName[entry.session.status] || ago(entry.session.lastActivityAtMs)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {unavailable.map((line) => <p key={line} className="hint">{line}</p>)}
    </>
  );
}

/** One run the phone started or accepted: how it goes, and what it waits for. */
/** Why a run ended, in words, for the codes a person meets; others show as they are. */
const endedWhy: Record<string, string> = {
  native_agent_cancel_delivery_uncertain: "Stop is unconfirmed. Check the workspace before sending another turn.",
  native_agent_reconciliation_required: "Outcome unknown. Open Handoffs and recovery to reconcile without rerunning.",
  native_agent_cancelled: "It was stopped before it finished.",
  native_agent_quota_exhausted: "Quota exhausted. Continue this session after the reset.",
  native_agent_failed: "The Agent ended with an error.",
  native_agent_interrupted: "It was interrupted before it finished.",
  native_agent_interrupted_on_restart: "Maris restarted during the turn.",
  native_agent_outcome_unknown: "Outcome unknown. Check the session and files before starting another turn.",
  native_agent_start_failed: "The Agent could not start.",
  native_agent_full_access_revoked: "Full Access was turned off while it ran.",
};

function TaskScreen({ hostRef, taskId, changes, onBack, onApproval, onSession, onRecovery }: { onRecovery: () => void; onSession: (entry: SessionEntry) => void; hostRef: string; taskId: string; changes: number; onBack: () => void; onApproval: (item: AttentionItem) => void }) {
  const [current, setCurrent] = useState<Task | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [busy, setBusy] = useState(false);
  const output = current?.status.output;
  const handoff = current?.handoff;
  const returning = !!handoff && !handoff.retryRequired &&
    ["agent_running", "returning_result", "applying_result"].includes(handoff.state);
  const stopping = current?.status.code === "native_agent_cancel_requested";
  const going = stopping || !current || current.status.state === "queued" || current.status.state === "running";

  useEffect(() => {
    let stopped = false;
    if (busy) return;
    const readNow = () =>
      readTask(hostRef, taskId)
        .then((next) => { if (!stopped) { setCurrent(next); setProblem(null); } })
        .catch((reason) => !stopped && setProblem(problemOf(reason)));
    void readNow();
    // Events tell of approvals and endings; a slow read keeps the state honest in between.
    const timer = (going || returning) && !busy ? window.setInterval(readNow, 3000) : undefined;
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [hostRef, taskId, changes, going, returning, busy]);

  const waiting = current?.status.nativeDecisions?.filter((review) => review.state === "pending") ?? [];
  // Only the device that started a run decides its approvals: the Host's
  // attention list carries this run's approval only if that is this phone.
  const [mine, setMine] = useState<AttentionItem | null>(null);
  const asks = waiting.length > 0;
  useEffect(() => {
    if (!asks) return setMine(null);
    let stopped = false;
    attention(hostRef)
      .then((list) => !stopped && setMine(list.items.find((item) => item.id === `approval:${taskId}`) ?? null))
      .catch((reason) => !stopped && setProblem(problemOf(reason)));
    return () => {
      stopped = true;
    };
  }, [hostRef, taskId, asks, changes]);
  const stop = () => {
    if (!current) return;
    setBusy(true);
    stopTask(hostRef, current)
      .then(setCurrent)
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <>
      <div className="bar">
        <button type="button" className="link" onClick={onBack}>Back</button>
        <span className="meta">{stopping ? "Stopping…" : current ? current.status.code === "native_agent_quota_exhausted" ? "Quota exhausted" : current.status.state === "running" && current.status.code === "native_agent_awaiting_native_decision" ? "Waiting" : statusName[current.status.state] ?? current.status.state : "Reading…"}</span>
        <span />
      </div>
      {current ? (
        <div className="card">
          <p className="meta">{agentName(current.status.agentId)} in {current.status.workspaceName}</p>
          {stopping ? <p role="status">Stopping… Waiting for confirmation.</p> : null}
          {current.status.state === "completed" ? <>
            <p className="meta">Turn ended · check the work before relying on it.</p>
            {output?.schemaVersion === "pastey-native-text-output-v1" && typeof output.text === "string" && typeof output.truncated === "boolean"
              ? <p className="result">{output.text}{output.truncated ? "… (partial reply)" : ""}</p>
              : <p className="hint">No readable reply. Check the native session.</p>}
          </> : null}
          {handoff && (current.status.state === "completed" || handoff.retryRequired || handoff.state === "conflict_recovery_required") && (
            <>
              <p role="status">{handoff.appliedHere ? "Returned files applied to the original folder."
                : handoff.retryRequired ? "The result is retained. Retry the return without rerunning the Agent."
                : handoff.state === "conflict_recovery_required" ? "The original changed. Compare both copies on the sending computer."
                : handoff.state === "completed" ? "Result sent back. Check the original computer for Apply."
                : returning ? "Waiting for confirmation that the result was applied."
                : "Apply is unconfirmed. Check recovery before starting another turn."}</p>
              {!handoff.appliedHere && <button type="button" className="quiet" onClick={onRecovery}>Handoffs and recovery</button>}
            </>
          )}
          {current.status.code === "native_agent_quota_exhausted" ? <QuotaReminder reset={current.status.result} /> : current.status.result ? <p className="result">{current.status.result}</p> : null}
          {!stopping && current.status.state === "queued" ? (
            <p className="hint">Start pending. Check Needs you on the receiving computer for a request.</p>
          ) : null}
          {!stopping && current.status.state === "running" && !current.status.result && current.status.code !== "native_agent_awaiting_native_decision" ? (
            <p className="hint">The turn is running. You can leave this screen.</p>
          ) : null}
          {current.status.code && !going && current.status.code !== "native_agent_completed" ? (
            <p className="hint">{endedWhy[current.status.code] ?? `(${current.status.code})`}</p>
          ) : null}
          {asks && mine ? (
            <button type="button" className="primary" onClick={() => onApproval(mine)}>
              It waits for your approval
            </button>
          ) : asks ? (
            <p className="hint">It waits for an approval from the device that asked for this run.</p>
          ) : current.status.state === "running" && current.status.code === "native_agent_awaiting_native_decision" ? (
            <p className="hint">The Agent reports that it is waiting, but the reason is not available here. Check the session in its own client on the computer.</p>
          ) : null}
          {current.localSession && <button type="button" className="quiet" disabled={busy} onClick={async () => {
            setBusy(true);
            try {
              const { sessions } = await listSessions(hostRef);
              const entry = sessions.find(e => e.placeId && e.session.provider === current.localSession?.provider && e.session.sessionId === current.localSession.sessionId);
              if (entry) onSession(entry);
              else setProblem({ code: "unavailable", message: "Session not listed yet. Check the folder on the computer or try again." });
            } catch (reason) { setProblem(problemOf(reason)); }
            finally { setBusy(false); }
          }}>{going ? "View session" : "Open session to continue"}</button>}
          {going && !stopping ? <button type="button" className="quiet" disabled={busy} onClick={stop}>Stop</button> : null}
        </div>
      ) : null}
      {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
    </>
  );
}

type WorkRow = { section: string; taskId: string; label: string; request?: AttentionItem };
type Snapshot = { time: number; rows: WorkRow[] };
// Only counts and time survive closing the overview. Never cache task content on disk.
const lastSeen = new Map<string, { time: number; counts: string }>();
const sections = ["Needs you", "Running now", "Queued", "Finished", "Failed", "Outcome unknown"];

function Overview({ hosts, onOpen }: { hosts: HostSummary[]; onOpen: (host: string, task?: string) => void }) {
  const [snapshots, setSnapshots] = useState<Record<string, Snapshot>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const refs = JSON.stringify(hosts.filter(h => h.unlocked).map(h => h.hostRef));
  useEffect(() => {
    let active = true;
    const timers = new Set<number>();
    const sync = async (ref: string) => {
      if (!active) return;
      try {
        if (document.hidden) return;
        const sessions = await listSessions(ref);
        const needs = await attention(ref);
        if (!active) return;
        const rows: WorkRow[] = needs.items.map(item => ({
          section: ({ finished: "Finished", failed: "Failed", unknown: "Outcome unknown" } as Record<string, string>)[item.kind] ?? "Needs you",
          taskId: item.taskId, label: describe(item), request: item.kind === "request" ? item : undefined,
        }));
        for (const run of [...sessions.runs, ...sessions.hostedRuns, ...sessions.remoteRuns]) {
          if (rows.some(row => row.taskId === run.taskId)) continue;
          const where = "agent" in run ? run.agent : agentName(run.agentId) + (sessions.remoteRuns.includes(run) ? " on " : " for ") + run.deviceName;
          rows.push({ section: "state" in run && run.state === "queued" ? "Queued" : "Running now", taskId: run.taskId, label: where + " · " + run.place });
        }
        const time = Date.now();
        lastSeen.set(ref, { time, counts: sections.flatMap(s => {
          const count = rows.filter(row => row.section === s).length;
          return count ? [s + " " + count] : [];
        }).join(" · ") || "No active or unseen tasks" });
        setSnapshots(old => ({ ...old, [ref]: { time, rows } }));
        setErrors(old => ({ ...old, [ref]: "" }));
      } catch (reason) {
        if (active) setErrors(old => ({ ...old, [ref]: problemOf(reason).message }));
      } finally {
        if (active) {
          const timer = window.setTimeout(() => { timers.delete(timer); void sync(ref); }, 15000);
          timers.add(timer);
        }
      }
    };
    setSnapshots({});
    for (const ref of JSON.parse(refs)) void sync(ref);
    return () => { active = false; timers.forEach(t => window.clearTimeout(t)); };
  }, [refs]);
  const work = hosts.flatMap(host => host.unlocked && !errors[host.hostRef]
    ? (snapshots[host.hostRef]?.rows ?? []).map(row => ({ host, row })) : []);
  return <>
    {hosts.map(host => {
      const last = lastSeen.get(host.hostRef);
      const current = host.unlocked && snapshots[host.hostRef] && !errors[host.hostRef];
      return <p className="meta" key={host.hostRef}>{host.name} · {current ? "Synced" : "Last known"} {last ? new Date(last.time).toLocaleString() + " · " + last.counts : "unavailable"}
        {host.unlocked && errors[host.hostRef] ? " · Sync failed. Retrying. " + errors[host.hostRef] : ""}</p>;
    })}
    {sections.map(section => {
      const group = work.filter(w => w.row.section === section);
      return group.length ? <section key={section}><h2>{section}</h2><ul className="list">
        {group.map(({host, row}) => <li key={host.hostRef + ":" + row.taskId}>
          <button className="row" type="button" onClick={() => onOpen(host.hostRef, row.request ? undefined : row.taskId)}>
            <span className="title">{row.label}</span><span className="meta">{host.name}</span>
          </button>
        </li>)}
      </ul></section> : null;
    })}
  </>;
}
