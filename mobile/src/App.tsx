import { useCallback, useEffect, useRef, useState } from "react";
import {
  acceptRequest,
  agentName,
  attention,
  continueSession,
  decide,
  denyRequest,
  fetchShared,
  findItem,
  forgetHost,
  listPlaces,
  listSessions,
  listShared,
  lockHosts,
  newConversation,
  onHostEvent,
  onLink,
  pairHost,
  phoneStatus,
  problemOf,
  scanCode,
  sendFile,
  sessionHistory,
  shareText,
  stopTask,
  takeLink,
  task as readTask,
  taskStatus,
  turnOffPush,
  turnOnPush,
  unlockHost,
  type Attention,
  type Agent,
  type OpenLink,
  type AttentionItem,
  type DecisionReview,
  type HostSummary,
  type Paired,
  type PhoneStatus,
  type Place,
  type Fetched,
  type Problem,
  type Session,
  type SessionEntry,
  type SessionHistory,
  type SharedItem,
  type Task,
} from "./core";
import "./styles.css";

/** The app session ends after this long in the background (§7.7). */
const BACKGROUND_LOCK_MS = 5 * 60 * 1000;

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
        setStatus(next);
        setProblem(null);
      })
      .catch((reason) => setProblem(problemOf(reason)));
  }, []);

  useEffect(refresh, [refresh]);

  // A tapped notification or a maris:// link opens its computer, and the
  // item once that computer is unlocked.
  useEffect(() => {
    const take = () => {
      if (document.visibilityState !== "visible") return;
      takeLink()
        .then((link) => {
          if (!link) return;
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

  // Leaving the app open in the background ends every app session.
  useEffect(() => {
    let timer: number | undefined;
    let hiddenAt: number | null = null;
    const changed = () => {
      window.clearTimeout(timer);
      if (document.visibilityState === "hidden") {
        hiddenAt = Date.now();
        timer = window.setTimeout(() => void lockHosts().then(refresh), BACKGROUND_LOCK_MS);
      } else if (hiddenAt !== null) {
        // iOS suspends an app in the background, so the timer may not have run.
        if (Date.now() - hiddenAt >= BACKGROUND_LOCK_MS) void lockHosts().then(refresh);
        hiddenAt = null;
      }
    };
    document.addEventListener("visibilitychange", changed);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", changed);
    };
  }, [refresh]);

  const host = screen.name === "host" ? status?.hosts.find((item) => item.hostRef === screen.hostRef) : undefined;

  return (
    <main className="app">
      {problem && !status ? <p className="problem" role="alert">{problem.message}</p> : null}
      {screen.name === "hosts" && status ? (
        <HostsScreen
          status={status}
          onPair={() => setScreen({ name: "pair" })}
          onOpen={(hostRef) => setScreen({ name: "host", hostRef })}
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
  onOpen,
  onNotifications,
}: {
  status: PhoneStatus;
  onPair: () => void;
  onOpen: (hostRef: string) => void;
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
                <span className="meta">{host.unlocked ? "Unlocked" : host.connected ? "Connected" : "Not connected"}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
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

/**
 * Notifications through a push relay (§7.5). The relay forwards what a
 * computer sealed for this phone and cannot read it; without one the app
 * still reads everything whenever it opens.
 */
function NotificationsScreen({ status, onChanged, onBack }: { status: PhoneStatus; onChanged: () => void; onBack: () => void }) {
  const [relay, setRelay] = useState(status.push?.relayUrl ?? "");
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
          A computer tells this phone when something needs it through a relay. The relay passes on what the computer sealed for this phone; it
          cannot read it. Without a relay, Maris reads everything when you open it.
        </p>
        <label>
          Relay
          <input value={relay} onChange={(event) => setRelay(event.target.value)} placeholder="https://relay.example" inputMode="url" autoCapitalize="off" autoCorrect="off" spellCheck={false} />
        </label>
        {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
        {notes.map((note) => (
          <p key={note} className="hint">{note}</p>
        ))}
        <button type="submit" className="primary" disabled={busy || !relay.trim()}>
          {busy ? "Turning on…" : status.push ? "Use this relay" : "Turn on"}
        </button>
        {status.push ? (
          <>
            <p className="hint">
              On through {status.push.relayUrl}.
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

  const submit = () => {
    setBusy(true);
    setProblem(null);
    pairHost(ticket, code, label)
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
          submit();
        }}
      >
        <button
          type="button"
          className="primary"
          disabled={busy}
          onClick={() => {
            setProblem(null);
            scanCode()
              .then((text) => setTicket(text))
              .catch((reason) => {
                const found = problemOf(reason);
                if (found.message !== "Cancelled.") setProblem(found);
              });
          }}
        >
          Scan the code
        </button>
        <label>
          Or paste the ticket
          <textarea value={ticket} onChange={(event) => setTicket(event.target.value)} rows={3} placeholder="maris-pair:…" autoCapitalize="off" autoCorrect="off" spellCheck={false} />
        </label>
        <label>
          Code shown on the computer
          <input value={code} onChange={(event) => setCode(event.target.value)} inputMode="text" autoCapitalize="characters" autoCorrect="off" />
        </label>
        <label>
          This phone's name there
          <input value={label} onChange={(event) => setLabel(event.target.value)} maxLength={64} />
        </label>
        {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
        <button type="submit" className="primary" disabled={busy || !ticket.trim() || !code.trim()}>{busy ? "Pairing…" : "Pair"}</button>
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
  | { name: "session"; placeId: string; session: Session }
  | { name: "new" }
  | { name: "task"; taskId: string; back?: View };

function HostScreen({
  host,
  fingerprint,
  opening,
  onOpened,
  onChanged,
  onBack,
}: {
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
  const [view, setView] = useState<View>({ name: "home" });
  const [changes, setChanges] = useState(0);
  const hostRef = host.hostRef;
  // Opening something by hand drops a message about what was there before.
  const go = (next: View) => {
    setProblem(null);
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
      {!host.unlocked ? (
        <div className="empty">
          {opening ? <p className="hint">Unlock to see what needs you.</p> : null}
          <button type="button" className="primary" disabled={busy} onClick={unlock}>{busy ? "Unlocking…" : "Unlock"}</button>
          <button
            type="button"
            className="quiet"
            onClick={() => void forgetHost(hostRef).then(onBack)}
          >
            Forget this computer
          </button>
        </div>
      ) : view.name === "approval" ? (
        <ApprovalScreen hostRef={hostRef} item={view.item} onDone={view.back ?? home} />
      ) : view.name === "request" ? (
        <RequestScreen hostRef={hostRef} item={view.item} onDone={home} onTask={(taskId) => go({ name: "task", taskId })} />
      ) : view.name === "conversations" ? (
        <ConversationsScreen
          hostRef={hostRef}
          changes={changes}
          onBack={home}
          onOpen={(entry) => go({ name: "session", placeId: entry.placeId!, session: entry.session })}
          onNew={() => go({ name: "new" })}
          onTask={(taskId) => go({ name: "task", taskId, back: view })}
        />
      ) : view.name === "session" ? (
        <SessionScreen
          hostRef={hostRef}
          placeId={view.placeId}
          session={view.session}
          changes={changes}
          onBack={() => go({ name: "conversations" })}
          onTask={(taskId) => go({ name: "task", taskId, back: view })}
        />
      ) : view.name === "new" ? (
        <NewConversationScreen hostRef={hostRef} onBack={() => go({ name: "conversations" })} onTask={(taskId) => go({ name: "task", taskId })} />
      ) : view.name === "task" ? (
        <TaskScreen
          hostRef={hostRef}
          taskId={view.taskId}
          changes={changes}
          onBack={() => (view.back ? go(view.back) : go({ name: "conversations" }))}
          onApproval={(item) => go({ name: "approval", item, back: () => go(view) })}
        />
      ) : (
        <>
          <NeedsYou
            needs={needs}
            onOpen={(item) => go(item.kind === "request" ? { name: "request", item } : { name: "approval", item })}
          />
          <h2>Conversations</h2>
          <ul className="list">
            <li>
              <button type="button" className="row" onClick={() => go({ name: "conversations" })}>
                <span className="title">The Agents' sessions on {host.name}</span>
                <span className="meta">Open</span>
              </button>
            </li>
          </ul>
          <Share hostRef={hostRef} items={shared} onShared={read} />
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
                <div className="row">
                  <span className="title">{describe(item)}</span>
                  {item.leftoverCommands ? <span className="meta">{item.leftoverCommands} command(s) may still run</span> : null}
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** One approval, shown exactly as the Agent asked; the answer names what was shown. */
function ApprovalScreen({ hostRef, item, onDone }: { hostRef: string; item: AttentionItem; onDone: () => void }) {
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
      .then(onDone)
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
          {review.unavailableReason ? <p className="hint">This cannot be answered here ({review.unavailableReason}).</p> : null}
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
    shareText(hostRef, text, copy)
      .then(() => {
        setText("");
        onShared();
      })
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  const open = (item: SharedItem) => {
    fetchShared(hostRef, item.itemId)
      .then((answer) => {
        setFetched(answer);
        onShared();
      })
      .catch((reason) => setProblem(problemOf(reason)));
  };

  return (
    <>
      <h2>Share</h2>
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        <textarea value={text} onChange={(event) => setText(event.target.value)} rows={3} placeholder="Text for the computer" />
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
        {sent ? <p className="hint">{sent}</p> : null}
      </form>
      {waiting.length > 0 ? (
        <ul className="list">
          {waiting.map((item) => (
            <li key={item.itemId}>
              <button type="button" className="row" onClick={() => open(item)}>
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

function ago(ms?: number): string {
  if (!ms) return "";
  const minutes = Math.round((Date.now() - ms) / 60000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.round(minutes / 60);
  return hours < 24 ? `${hours} h` : `${Math.round(hours / 24)} d`;
}

const statusName: Record<string, string> = {
  running: "Running",
  idle: "Idle",
  completed: "Done",
  interrupted: "Interrupted",
  failed: "Failed",
  unknown: "",
  queued: "Queued",
  cancelled: "Stopped",
};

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

/** One session as the desk shows it, and its next turn. */
function SessionScreen({ hostRef, placeId, session, changes, onBack, onTask }: { hostRef: string; placeId: string; session: Session; changes: number; onBack: () => void; onTask: (taskId: string) => void }) {
  const [history, setHistory] = useState<SessionHistory | null>(null);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    sessionHistory(hostRef, placeId, session).then(setHistory).catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef, placeId, session, changes]);

  const send = () => {
    if (!history) return;
    setBusy(true);
    setProblem(null);
    continueSession(hostRef, history, text)
      .then((started) => {
        setText("");
        onTask(started.status.taskId);
      })
      .catch((reason) => {
        const found = problemOf(reason);
        setProblem(found);
        // It moved on: show where it ends now before the next try.
        if (found.code === "companion_state_moved") sessionHistory(hostRef, placeId, session).then(setHistory).catch(() => undefined);
      })
      .finally(() => setBusy(false));
  };

  const current = history?.snapshot.session ?? session;
  return (
    <>
      <div className="bar">
        <button type="button" className="link" onClick={onBack}>Sessions</button>
        <span className="meta">{[agentName(current.provider), statusName[current.status]].filter(Boolean).join(" · ")}</span>
        <span />
      </div>
      <h2>{current.title || "Untitled session"}</h2>
      {!history ? <p className="hint">Reading…</p> : (
        <div className="thread">
          {!history.snapshot.historyComplete ? <p className="hint">Only the latest of it.</p> : null}
          {history.snapshot.recent.map((entry, index) => (
            <div key={index} className={entry.role === "user" ? "bubble mine" : "bubble"}>
              <p>{entry.text}</p>
              {entry.role !== "user" ? <span className="meta">{agentName(current.provider)} says</span> : null}
            </div>
          ))}
        </div>
      )}
      {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        <textarea value={text} onChange={(event) => setText(event.target.value)} rows={3} placeholder="The next turn" />
        <button type="submit" className="primary" disabled={busy || !history || !text.trim() || current.status === "running"}>
          {current.status === "running" ? "It is running" : busy ? "Sending…" : "Send"}
        </button>
      </form>
    </>
  );
}

const AGENTS: Agent[] = ["codex", "claude_code"];

/** The first turn of a new conversation, in one of this computer's folders. */
function NewConversationScreen({ hostRef, onBack, onTask }: { hostRef: string; onBack: () => void; onTask: (taskId: string) => void }) {
  const [places, setPlaces] = useState<Place[] | null>(null);
  const [placeId, setPlaceId] = useState("");
  const [agent, setAgent] = useState<Agent>("codex");
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    listPlaces(hostRef)
      .then((answer) => {
        setPlaces(answer.places);
        if (answer.places[0]) setPlaceId(answer.places[0].placeId);
      })
      .catch((reason) => setProblem(problemOf(reason)));
  }, [hostRef]);

  const place = places?.find((item) => item.placeId === placeId);
  const start = () => {
    if (!place) return;
    setBusy(true);
    setProblem(null);
    newConversation(hostRef, place, agent, text)
      .then((started) => onTask(started.status.taskId))
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <>
      <div className="bar">
        <button type="button" className="link" onClick={onBack}>Sessions</button>
        <span />
        <span />
      </div>
      <h2>New conversation</h2>
      {places && places.length === 0 ? <p className="hint">Choose a folder on the computer first: the phone works only in folders the desk has opened.</p> : null}
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          start();
        }}
      >
        <label>
          Folder
          <select value={placeId} onChange={(event) => setPlaceId(event.target.value)}>
            {places?.map((item) => <option key={item.placeId} value={item.placeId}>{item.name}</option>)}
          </select>
        </label>
        <div className="segments" role="radiogroup">
          {AGENTS.map((item) => (
            <button key={item} type="button" role="radio" aria-checked={agent === item} className={agent === item ? "segment on" : "segment"} onClick={() => setAgent(item)}>
              {agentName(item)}
            </button>
          ))}
        </div>
        <textarea value={text} onChange={(event) => setText(event.target.value)} rows={4} placeholder="What should it do?" />
        {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
        <button type="submit" className="primary" disabled={busy || !place || !text.trim()}>{busy ? "Starting…" : "Start"}</button>
      </form>
    </>
  );
}

/** One run the phone started or accepted: how it goes, and what it waits for. */
/** Why a run ended, in words, for the codes a person meets; others show as they are. */
const endedWhy: Record<string, string> = {
  native_agent_cancelled: "It was stopped before it finished.",
  native_agent_failed: "The Agent ended with an error.",
  native_agent_interrupted: "It was interrupted before it finished.",
  native_agent_interrupted_on_restart: "The computer restarted while it ran.",
  native_agent_outcome_unknown: "The computer could not tell how it ended.",
  native_agent_start_failed: "The Agent could not start.",
  native_agent_full_access_revoked: "Full Access was turned off while it ran.",
};

function TaskScreen({ hostRef, taskId, changes, onBack, onApproval }: { hostRef: string; taskId: string; changes: number; onBack: () => void; onApproval: (item: AttentionItem) => void }) {
  const [current, setCurrent] = useState<Task | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [busy, setBusy] = useState(false);
  const going = !current || current.status.state === "queued" || current.status.state === "running";

  useEffect(() => {
    let stopped = false;
    const readNow = () =>
      readTask(hostRef, taskId)
        .then((next) => !stopped && setCurrent(next))
        .catch((reason) => !stopped && setProblem(problemOf(reason)));
    void readNow();
    // Events tell of approvals and endings; a slow read keeps the state honest in between.
    const timer = going ? window.setInterval(readNow, 3000) : undefined;
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [hostRef, taskId, changes, going]);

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
        <span className="meta">{current ? statusName[current.status.state] ?? current.status.state : "Reading…"}</span>
        <span />
      </div>
      {current ? (
        <div className="card">
          <p className="meta">{agentName(current.status.agentId)} in {current.status.workspaceName}</p>
          {current.status.result ? <p className="result">{current.status.result}</p> : going ? <p className="hint">It runs on the computer; you can leave this screen.</p> : null}
          {current.status.code && !going && current.status.code !== "native_agent_completed" ? (
            <p className="hint">{endedWhy[current.status.code] ?? `(${current.status.code})`}</p>
          ) : null}
          {asks && mine ? (
            <button type="button" className="primary" onClick={() => onApproval(mine)}>
              It waits for your approval
            </button>
          ) : asks ? (
            <p className="hint">It waits for an approval from the device that asked for this run.</p>
          ) : null}
          {going ? <button type="button" className="quiet" disabled={busy} onClick={stop}>Stop</button> : null}
        </div>
      ) : null}
      {problem ? <p className="problem" role="alert">{problem.message}</p> : null}
    </>
  );
}
