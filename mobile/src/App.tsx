import { useCallback, useEffect, useRef, useState } from "react";
import {
  attention,
  decide,
  fetchShared,
  forgetHost,
  listShared,
  lockHosts,
  onHostEvent,
  pairHost,
  phoneStatus,
  problemOf,
  shareText,
  taskStatus,
  unlockHost,
  type Attention,
  type AttentionItem,
  type DecisionReview,
  type HostSummary,
  type Paired,
  type PhoneStatus,
  type Problem,
  type SharedItem,
} from "./core";
import "./styles.css";

/** The app session ends after this long in the background (§7.7). */
const BACKGROUND_LOCK_MS = 5 * 60 * 1000;

type Screen = { name: "hosts" } | { name: "pair" } | { name: "host"; hostRef: string };

/**
 * The Companion: the computers this phone works with, what needs the user
 * there, and sharing. The phone directs; each computer checks and acts.
 */
export function App() {
  const [status, setStatus] = useState<PhoneStatus | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [screen, setScreen] = useState<Screen>({ name: "hosts" });

  const refresh = useCallback(() => {
    phoneStatus()
      .then((next) => {
        setStatus(next);
        setProblem(null);
      })
      .catch((reason) => setProblem(problemOf(reason)));
  }, []);

  useEffect(refresh, [refresh]);

  // Leaving the app open in the background ends every app session.
  useEffect(() => {
    let timer: number | undefined;
    const changed = () => {
      window.clearTimeout(timer);
      if (document.visibilityState === "hidden") {
        timer = window.setTimeout(() => void lockHosts().then(refresh), BACKGROUND_LOCK_MS);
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
        <HostsScreen status={status} onPair={() => setScreen({ name: "pair" })} onOpen={(hostRef) => setScreen({ name: "host", hostRef })} />
      ) : null}
      {screen.name === "pair" && status ? (
        <PairScreen
          fingerprint={status.fingerprint}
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
          host={host}
          fingerprint={status?.fingerprint ?? ""}
          onChanged={refresh}
          onBack={() => {
            refresh();
            setScreen({ name: "hosts" });
          }}
        />
      ) : null}
    </main>
  );
}

function HostsScreen({ status, onPair, onOpen }: { status: PhoneStatus; onPair: () => void; onOpen: (hostRef: string) => void }) {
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
      <footer className="foot">
        <span>This phone's key {status.fingerprint}</span>
        {status.softwareKey ? <span className="warn">Simulator key: nothing asks for Face ID.</span> : null}
      </footer>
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
        <label>
          Pairing ticket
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

function HostScreen({ host, fingerprint, onChanged, onBack }: { host: HostSummary; fingerprint: string; onChanged: () => void; onBack: () => void }) {
  const [problem, setProblem] = useState<Problem | null>(null);
  const [busy, setBusy] = useState(false);
  const [needs, setNeeds] = useState<Attention | null>(null);
  const [shared, setShared] = useState<SharedItem[]>([]);
  const [open, setOpen] = useState<AttentionItem | null>(null);
  const hostRef = host.hostRef;

  const read = useCallback(() => {
    if (!host.unlocked) return;
    attention(hostRef).then(setNeeds).catch((reason) => setProblem(problemOf(reason)));
    listShared(hostRef).then((list) => setShared(list.items)).catch((reason) => setProblem(problemOf(reason)));
  }, [host.unlocked, hostRef]);

  useEffect(read, [read]);

  const readRef = useRef(read);
  readRef.current = read;
  useEffect(() => {
    const stop = onHostEvent((event) => {
      if (event.hostRef !== hostRef) return;
      if (event.kind === "closed") onChanged();
      else readRef.current();
    });
    return () => void stop.then((unlisten) => unlisten());
  }, [hostRef, onChanged]);

  const unlock = () => {
    setBusy(true);
    setProblem(null);
    unlockHost(hostRef)
      .then(onChanged)
      .catch((reason) => setProblem(problemOf(reason)))
      .finally(() => setBusy(false));
  };

  return (
    <section>
      <header className="bar">
        <button type="button" className="link" onClick={onBack}>Computers</button>
        <h1>{host.name}</h1>
        <span />
      </header>
      {problem ? (
        <p className="problem" role="alert">
          {problem.code === "companion_grant_inactive"
            ? `${host.name} has not made this phone its Companion yet. On the computer, grant it after checking this key: ${fingerprint}.`
            : problem.message}
        </p>
      ) : null}
      {!host.unlocked ? (
        <div className="empty">
          <button type="button" className="primary" disabled={busy} onClick={unlock}>{busy ? "Unlocking…" : "Unlock"}</button>
          <button
            type="button"
            className="quiet"
            onClick={() => void forgetHost(hostRef).then(onBack)}
          >
            Forget this computer
          </button>
        </div>
      ) : open ? (
        <ApprovalScreen hostRef={hostRef} item={open} onDone={() => { setOpen(null); read(); }} />
      ) : (
        <>
          <NeedsYou needs={needs} onOpen={setOpen} />
          <Share hostRef={hostRef} items={shared} onShared={read} />
        </>
      )}
    </section>
  );
}

function describe(item: AttentionItem): string {
  const where = item.place ? ` in ${item.place}` : "";
  switch (item.kind) {
    case "approval":
      return `${item.agent} waits for your approval${where}`;
    case "request":
      return `${item.agent} is asked for${where}`;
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
              {item.kind === "approval" ? (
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
  const [fetched, setFetched] = useState<string | null>(null);
  const waiting = items.filter((item) => item.direction === "to_phone");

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
        setFetched(answer.text ?? `${item.name ?? "A file"} (${item.size} bytes)`);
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
      {fetched ? <pre className="card code">{fetched}</pre> : null}
    </>
  );
}
