import { addPluginListener, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** What the phone's core reports when a call fails. */
export type Problem = { code: string; message: string };

export function problemOf(reason: unknown): Problem {
  if (reason && typeof reason === "object" && "message" in reason) return reason as Problem;
  return { code: "phone_unknown", message: String(reason) };
}

/** `resuming`: opening again on its own after the app came back. */
export type HostSummary = { hostRef: string; name: string; connected: boolean; unlocked: boolean; resuming: boolean };

export type PhoneStatus = {
  hostRef: string;
  /** The Companion key's fingerprint, which a computer shows when its user grants this phone. */
  fingerprint: string | null;
  /** Why this phone has no Companion key yet (no passcode), for the user. */
  keyProblem: string | null;
  /** A software key stands in for the Secure Enclave key (simulator). */
  softwareKey: boolean;
  hosts: HostSummary[];
  /** Notifications through a relay, once turned on; `told` are the computers given this phone's target. */
  push: { relayUrl: string; told: string[] } | null;
};

export type Paired = { hostRef: string; name: string; fingerprint: string };

export type SessionOpened = { notAfter: number; grantId: string; stepUpPolicy: Record<string, boolean> };
/** An unlock, and why the computer could not be told about notifications, if it could not. */
export type Unlocked = { session: SessionOpened; pushProblem: string | null };
/** Where a tapped notification or a maris:// link points. */
export type OpenLink = { hostRef: string; collapseId: string };
export type FoundItem = { kind: "attention"; item: AttentionItem } | { kind: "shared"; item: SharedItem };

export type AttentionItem = {
  id: string;
  kind: "request" | "approval" | "finished" | "failed" | "unknown" | string;
  taskId: string;
  agent: string;
  place?: string;
  fromHostRef?: string;
  /** For a request: the asking device, as the computer names it. */
  fromDevice?: string;
  expiresAt?: number;
  endedAt?: number;
  leftoverCommands?: number;
  onHostRef?: string;
  stateVersion: string;
};

export type Attention = { version: string; items: AttentionItem[] };

export type SharedItem = {
  itemId: string;
  direction: "from_phone" | "to_phone";
  kind: "text" | "file";
  name?: string;
  mimeType?: string;
  size: number;
  createdAt: number;
  fetchedAt?: number;
};

export type DecisionReview = {
  reviewRef: string;
  kind: string;
  state: string;
  canAccept: boolean;
  canDecline: boolean;
  unavailableReason?: string;
  content?: {
    command?: string;
    cwd?: string;
    reason?: string;
    networkHost?: string;
    fileChanges?: { path: string; change: string; moveTo?: string; diff: string }[];
  };
  contentDigest: string;
  expiresAt: number;
};

export const phoneStatus = () => invoke<PhoneStatus>("phone_status");
export const pairHost = (ticket: string, code: string, label: string) => invoke<Paired>("pair_host", { ticket, code, label });
export const unlockHost = (hostRef: string) => invoke<Unlocked>("unlock_host", { hostRef });
/** Reads the QR code a computer shows (its pairing ticket). */
export const scanCode = () => invoke<string>("scan_code");
export const forgetHost = (hostRef: string) => invoke<void>("forget_host", { hostRef });
/** Asks to show notifications, registers with the relay, and tells the unlocked computers. */
export const turnOnPush = (relayUrl: string) => invoke<{ problems: { hostRef: string; message: string }[] }>("turn_on_push", { relayUrl });
export const turnOffPush = () => invoke<void>("turn_off_push");
/** The notification tapped or link opened since the app last asked, once. */
export const takeLink = () => invoke<OpenLink | null>("take_link");
/** The item a link names, as the computer lists it now; null once it is gone. */
/** Calls `handle` when a notification is tapped or a link opened while the app runs. */
/** The phone changed by itself: the app left and came back. */
export const onPhoneChanged = (handle: () => void) => listen("phone-changed", handle);

export async function onLink(handle: () => void): Promise<() => void> {
  const opened = await listen("link-opened", handle);
  const tapped = await addPluginListener("maris-native", "tapped", handle).catch(() => null);
  return () => {
    opened();
    void tapped?.unregister();
  };
}
export const findItem = (hostRef: string, collapseId: string) => invoke<FoundItem | null>("find_item", { hostRef, collapseId });

/** One command to a Host (`CompanionCommandV1` as JSON). */
export function hostCall<T = unknown>(hostRef: string, command: unknown, stateVersion?: string) {
  return invoke<T>("host_call", { hostRef, command, stateVersion: stateVersion ?? null });
}

export const attention = (hostRef: string) => hostCall<Attention>(hostRef, { command: "attention" });
export const listShared = (hostRef: string) => hostCall<{ items: SharedItem[]; version: string }>(hostRef, { command: "list_shared" });
export const shareText = (hostRef: string, text: string, copyToClipboard: boolean) =>
  hostCall(hostRef, { command: "share_text", args: { text, copy_to_clipboard: copyToClipboard } });
/** What the computer holds for this phone: text, or a file kept in Files (Maris). */
export type Fetched = { item: SharedItem; text?: string; savedAs?: string; picture?: string | null };
export const fetchShared = (hostRef: string, itemId: string) => invoke<Fetched>("fetch_shared_item", { hostRef, itemId });

/** A file or photo for the computer; `copied` says whether an image reached its clipboard. */
export type FileSent = { item: SharedItem; copied: boolean; copyProblem: string | null };
export async function sendFile(hostRef: string, file: File, copy: boolean): Promise<FileSent> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const described = JSON.stringify({ name: file.name || "Photo", mimeType: file.type || "application/octet-stream", copy });
  return invoke<FileSent>("send_file", bytes, {
    headers: { "x-maris-host": encodeURIComponent(hostRef), "x-maris-file": encodeURIComponent(described) },
  });
}
export const taskStatus = (hostRef: string, taskId: string) =>
  hostCall<{ status: { nativeDecisions: DecisionReview[] } }>(hostRef, { command: "task_status", args: { task_id: taskId } });
export const decide = (hostRef: string, item: AttentionItem, review: DecisionReview, decision: "approve_once" | "deny") =>
  hostCall(
    hostRef,
    {
      command: "decide_native",
      args: { task_id: item.taskId, review_ref: review.reviewRef, content_digest: review.contentDigest, decision },
    },
    item.stateVersion
  );

// Conversations: the Agents' sessions in the computer's folders (Places).

export type Agent = "codex" | "claude_code";
/** An Agent by its provider (`codex`) or its capability id (`agent.coding.codex`, …). */
export const agentName = (agent: string) => (/(^|\.)codex($|_thread)/.test(agent) ? "Codex" : /claude_code/.test(agent) ? "Claude Code" : agent);

export type Place = { placeId: string; name: string; folder: string; usedAt: number; stateVersion: string };

export type Session = {
  provider: Agent;
  sessionId: string;
  workspace: string;
  title?: string;
  lastActivityAtMs?: number;
  status: "running" | "idle" | "completed" | "interrupted" | "failed" | "unknown";
};

export type SessionEntry = { placeId: string | null; session: Session; stateVersion: string };

/** A run still going: started here (`runs`), or one device asked another for. */
export type LocalRun = { taskId: string; place: string; agent: string };
export type DeviceRun = { taskId: string; bridgeId: string; deviceName: string; hostRef: string; place: string; agentId: string; state: string; stateVersion: string };

export type Sessions = {
  sessions: SessionEntry[];
  unavailable: { placeId: string; name: string; reason: string }[];
  runs: LocalRun[];
  /** Runs other devices asked this computer for. */
  hostedRuns: DeviceRun[];
  /** Runs this computer asked other devices for. */
  remoteRuns: DeviceRun[];
};

export type SessionHistory = {
  placeId: string;
  stateVersion: string;
  snapshot: {
    session: Session;
    historyComplete: boolean;
    /** `user`, or `agent_claim`: what the Agent said, not proof of it. */
    recent: { role: "user" | "agent_claim" | string; atMs?: number; text: string }[];
  };
};

export type TaskState = "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted" | string;
export type Task = {
  status: { taskId: string; agentId: string; workspaceName: string; state: TaskState; result?: string; code?: string; nativeDecisions?: DecisionReview[] };
  stateVersion: string;
};

const here = (placeId: string) => ({ kind: "here", place_id: placeId });
const sessionRef = (placeId: string, session: Session) => ({ place: here(placeId), agent: session.provider, session_id: session.sessionId });

export const listPlaces = (hostRef: string) => hostCall<{ places: Place[] }>(hostRef, { command: "list_places" });
export const listSessions = (hostRef: string) => hostCall<Sessions>(hostRef, { command: "list_sessions", args: { place_id: null } });
export const sessionHistory = (hostRef: string, placeId: string, session: Session) =>
  hostCall<SessionHistory>(hostRef, { command: "session_history", args: { session: sessionRef(placeId, session) } });
/** The next turn in a session, only while it still ends where the phone saw it. */
export const continueSession = (hostRef: string, history: SessionHistory, text: string) =>
  hostCall<Task>(
    hostRef,
    { command: "continue_session", args: { session: sessionRef(history.placeId, history.snapshot.session), text, model: null, effort: null } },
    history.stateVersion
  );
export const newConversation = (hostRef: string, place: Place, agent: Agent, text: string) =>
  hostCall<Task>(
    hostRef,
    { command: "new_conversation", args: { place: here(place.placeId), agent, text, model: null, effort: null, conversation_id: null } },
    place.stateVersion
  );
export const task = (hostRef: string, taskId: string) => hostCall<Task>(hostRef, { command: "task_status", args: { task_id: taskId } });
export const stopTask = (hostRef: string, current: Task) =>
  hostCall<Task>(hostRef, { command: "stop", args: { task_id: current.status.taskId } }, current.stateVersion);

// Requests: another device asks to run an Agent here. Accepting is Direct.
export const acceptRequest = (hostRef: string, item: AttentionItem) =>
  hostCall<Task>(hostRef, { command: "accept_request", args: { review_id: item.taskId } }, item.stateVersion);
export const denyRequest = (hostRef: string, item: AttentionItem) =>
  hostCall(hostRef, { command: "deny_request", args: { review_id: item.taskId } }, item.stateVersion);

/** What a Host said changed: read again. `closed`: the link ended. */
export type HostEvent = { hostRef: string; kind: "attention" | "shared" | "closed"; version?: string };

export function onHostEvent(handle: (event: HostEvent) => void): Promise<UnlistenFn> {
  return listen<HostEvent>("host-event", (event) => handle(event.payload));
}
