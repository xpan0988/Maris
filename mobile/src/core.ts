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
/** Pairs from a scan (it carries the code) or a pasted ticket with the typed `code`. */
export const pairHost = (ticket: string, code: string, label: string) => invoke<Paired>("pair_host", { ticket, code, label });
/** Whether scanned or pasted text carries the pairing code after its ticket. */
export const carriesCode = (text: string) => (text.split("#")[1] ?? "").trim() !== "";
export const reconnectHost = (hostRef: string) => invoke<void>("reconnect_host", { hostRef });
export const unlockHost = (hostRef: string) => invoke<Unlocked>("unlock_host", { hostRef });
/** Reads the QR code a computer shows (its pairing ticket and code). */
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
  hostCall<FileSent>(hostRef, { command: "share_text", args: { text, copy_to_clipboard: copyToClipboard } });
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

export type Agent = "codex" | "claude_code" | "dsh";
/** An Agent by its provider (`codex`) or its capability id (`agent.coding.codex`, …). */
export const agentName = (agent: string) => (/(^|\.)codex($|_thread)/.test(agent) ? "GPT" : /claude_code/.test(agent) ? "Claude" : /(^|\.)dsh($|_session)/.test(agent) ? "DeepSeek" : agent);

export type Place = { placeId: string; name: string; folder: string; usedAt: number; stateVersion: string };

export type Session = {
  provider: Agent;
  sessionId: string;
  workspace: string;
  title?: string;
  lastActivityAtMs?: number;
  live?: { state: string; detail?: string };
  resume?: { verdict: string };
  status: "quota_exhausted" | "running" | "idle" | "completed" | "interrupted" | "failed" | "unknown";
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
  /** Only for a session of this computer. */
  placeId?: string;
  stateVersion: string;
  /** Conversations here whose turns ran in it, and the sessions they may read. */
  conversations?: { conversationId: string; sources: Source[]; stateVersion: string }[];
  lineage?: { continues: unknown[]; continuedIn: unknown[] };
  snapshot: {
    session: Session;
    historyComplete: boolean;
    /** `user`, or `agent_claim`: what the Agent said, not proof of it. */
    recent: { role: "user" | "agent_claim" | string; atMs?: number; text: string }[];
  };
};

export type TaskState = "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted" | string;
export type Task = {
  handoff?: { state: string; appliedHere: boolean; retryRequired: boolean };
  localSession?: Pick<Session, "provider" | "sessionId">;
  status: { taskId: string; agentId: string; workspaceName: string; state: TaskState; output?: { schemaVersion?: string; text?: unknown; truncated?: boolean }; result?: string; code?: string; nativeDecisions?: DecisionReview[] };
  stateVersion: string;
};

/** Where work happens, never by path: a Place of the computer, or a folder a device shares with it. */
export type PlaceRef =
  | { kind: "here"; place_id: string }
  | { kind: "shared"; bridge_id: string; host_ref: string; scope_ref: string };
/** A session by its place, Agent and id. */
export type SessionRef = { place: PlaceRef; agent: string; session_id: string };

export const here = (placeId: string): PlaceRef => ({ kind: "here", place_id: placeId });
export const sessionRef = (place: PlaceRef, session: { provider: string; sessionId: string }): SessionRef => ({
  place,
  agent: session.provider,
  session_id: session.sessionId,
});

/** A place the phone can start work in, with the version a turn there names. */
export type PlaceChoice = { ref: PlaceRef; label: string; stateVersion: string };
/** A model and effort for a turn; null asks for the Agent's own default. */
export type TurnOptions = { model: string | null; effort: string | null };
const noOptions: TurnOptions = { model: null, effort: null };

export const listPlaces = (hostRef: string) => hostCall<{ places: Place[] }>(hostRef, { command: "list_places" });
export const listSessions = (hostRef: string) => hostCall<Sessions>(hostRef, { command: "list_sessions", args: { place_id: null } });
export const sessionHistory = (hostRef: string, ref: SessionRef) =>
  hostCall<SessionHistory>(hostRef, { command: "session_history", args: { session: ref } });
/** The next turn in a session, only while it still ends where the phone saw it. */
export const continueSession = (hostRef: string, ref: SessionRef, version: string, text: string, options: TurnOptions = noOptions) =>
  hostCall<Task>(hostRef, { command: "continue_session", args: { session: ref, text, ...options } }, version);
/** The first turn of a new conversation; `conversationId` names the one whose Sources it reads. */
export const newConversation = (
  hostRef: string,
  place: PlaceChoice,
  agent: Agent,
  text: string,
  options: TurnOptions = noOptions,
  conversationId: string | null = null
) =>
  hostCall<Task>(
    hostRef,
    { command: "new_conversation", args: { place: place.ref, agent, text, ...options, conversation_id: conversationId } },
    place.stateVersion
  );

// Sources: the sessions a new conversation may read, and Continue with….

export type SourceLocation =
  | { kind: "local"; folder: string }
  | { kind: "remote"; roomId: string; hostRef: string; deviceLabel: string; scopeRef: string; folderLabel: string };
export type Source = { id: string; provider: string; sessionId: string; title: string; location: SourceLocation; attachedAt: number };
export type Sources = { sources: Source[]; stateVersion: string };

/** A new conversation's id, made on the phone; its Sources hang on it. */
export function newConversationId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return `phone-${Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("")}`;
}
export const conversationSources = (hostRef: string, conversationId: string) =>
  hostCall<Sources>(hostRef, { command: "conversation_sources", args: { conversation_id: conversationId } });
export const attachSource = (hostRef: string, conversationId: string, version: string, source: SessionRef) =>
  hostCall<Sources>(hostRef, { command: "attach_source", args: { conversation_id: conversationId, source } }, version);
export const detachSource = (hostRef: string, conversationId: string, version: string, sourceId: string | null) =>
  hostCall<Sources>(hostRef, { command: "detach_source", args: { conversation_id: conversationId, source_id: sourceId } }, version);
/** Continue with…: the new conversation continues `source` with `agent` in `place`. Its first turn is newConversation. */
export const continueWith = (hostRef: string, conversationId: string, version: string, agent: Agent, place: PlaceRef, source: SessionRef) =>
  hostCall<Sources>(hostRef, { command: "continue_with", args: { conversation_id: conversationId, agent, place, source } }, version);

// What other devices share with this computer.

export type SharedScope = { scopeRef: string; label: string; readSessions: boolean; agentRequests: boolean; agentReads?: boolean; expiresAt?: number | null };
export type SharedSession = {
  provider: Agent;
  sessionId: string;
  scopeRef: string;
  workspaceLabel: string;
  title?: string | null;
  lastActivityAtMs?: number | null;
  status: Session["status"];
};
export type SharedWith = {
  bridgeId: string;
  hostRef: string;
  deviceName: string;
  fullAccess: boolean;
  scopes: { scope: SharedScope; stateVersion: string }[];
  sessions: { session: SharedSession; stateVersion: string }[];
};
export const sharedWith = (hostRef: string, bridgeId: string, deviceHostRef: string) =>
  hostCall<SharedWith>(hostRef, { command: "shared_with", args: { bridge_id: bridgeId, host_ref: deviceHostRef } });
export const sharedPlace = (shared: SharedWith, entry: { scope: SharedScope; stateVersion: string }): PlaceChoice => ({
  ref: { kind: "shared", bridge_id: shared.bridgeId, host_ref: shared.hostRef, scope_ref: entry.scope.scopeRef },
  label: `${entry.scope.label} on ${shared.deviceName}`,
  stateVersion: entry.stateVersion,
});

// The computer itself, read only: devices, permissions and configuration.

export type PairedDevice = { hostRef: string; label: string; displayFingerprint: string; connected: boolean };
export type Bridge = {
  bridgeId: string;
  status: string;
  pairingState: string;
  peerDeviceName: string | null;
  peerConnected: boolean;
  pairedDevices: PairedDevice[];
  shares: { grantId: string; deviceLabel: string; label: string; state: string; readSessions: boolean; agentRequests: boolean; agentReads: boolean; expiresAt: number | null }[];
  fullAccess: { grant: unknown | null; devices: { label?: string; deviceLabel?: string }[] };
  developerTerminals: { role: string; state: string; expiresAt?: number; fullAccess?: boolean }[];
};
export type DevicesAndPermissions = {
  bridges: Bridge[];
  fullAccessGiven: unknown[];
  trustedDevices: { label: string; displayFingerprint: string; revoked: boolean }[];
  companions: { deviceName: string; connected: boolean; signedIn: boolean; companion?: unknown }[];
};
export type ModelCatalog = {
  agent: Agent;
  state: string;
  models: { id: string; displayName: string; isDefault: boolean; efforts?: { id: string }[] | null; defaultEffort?: string | null }[];
  efforts: string[];
  note?: string | null;
};
export type Configuration = {
  executionDefault: unknown;
  codexNetworkFolders: { folder: string; since: number }[];
  internet: { enabled: boolean; running: boolean; problem: string | null };
  notifications: { local: boolean; includeDetails: boolean; program: string | null };
  agents: { agentId: string; displayName: string; state: string }[];
  models: ModelCatalog[];
};
export type HostStatus = { hostRef: string; deviceName: string; version: string };
export const hostStatus = (hostRef: string) => hostCall<HostStatus>(hostRef, { command: "host_status" });
export const devicesAndPermissions = (hostRef: string) => hostCall<DevicesAndPermissions>(hostRef, { command: "devices_and_permissions" });
export const hostConfiguration = (hostRef: string) => hostCall<Configuration>(hostRef, { command: "host_configuration" });
/** The devices of this computer's Bridges, for work there and handoffs. */
export const bridgeDevices = (devices: DevicesAndPermissions) =>
  devices.bridges.flatMap((bridge) => bridge.pairedDevices.map((device) => ({ bridgeId: bridge.bridgeId, device })));

// Handoffs and workspace movements.

export type Movement = {
  movementId: string;
  taskId: string;
  agentId: string;
  sourceWorkspaceName: string;
  targetHostRef: string;
  reviewSummary: string;
  state: string;
  code: string | null;
};
export type Recovery = {
  bridgeId: string;
  stateVersion: string;
  projection: { task: { taskId: string; agentId: string; workspaceName: string; state: string; code: string | null }; movement: Movement | null; targetHostRef: string | null };
};
export const listMovements = (hostRef: string) => hostCall<{ movements: Recovery[] }>(hostRef, { command: "list_movements" });
/** Asks the device that ran it what became of the task: a query, nothing runs again. */
export const reconcile = (hostRef: string, recovery: Recovery) =>
  hostCall(hostRef, { command: "reconcile", args: { bridge_id: recovery.bridgeId, task_id: recovery.projection.task.taskId } }, recovery.stateVersion);
/** Delivers the result again; the Agent does not run. */
export const retryReturn = (hostRef: string, recovery: Recovery, movementId: string) =>
  hostCall(hostRef, { command: "retry_return", args: { bridge_id: recovery.bridgeId, movement_id: movementId } }, recovery.stateVersion);
/** Whether the result can be delivered again, as the desk decides it. */
export const canRetryReturn = (movement: Movement | null) =>
  !!movement &&
  (movement.code === "result_return_retry_required" ||
    (movement.state === "interrupted" && ["result_apply_interrupted", "conflict_result_retention_required", "conflict_result_retention_failed"].includes(movement.code ?? "")));
export type MovementAnswer = { movement: Movement; stateVersion: string };
/** Proposes sending a Place's folder to a device for Codex to run `task` there; nothing moves until approved. */
export const proposeMovement = (hostRef: string, place: Place, bridgeId: string, targetHostRef: string, task: string, conversationId: string | null) =>
  hostCall<MovementAnswer>(
    hostRef,
    { command: "propose_movement", args: { place_id: place.placeId, bridge_id: bridgeId, target_host_ref: targetHostRef, task, conversation_id: conversationId } },
    place.stateVersion
  );
export const approveMovement = (hostRef: string, bridgeId: string, proposed: MovementAnswer) =>
  hostCall<MovementAnswer>(hostRef, { command: "approve_movement", args: { bridge_id: bridgeId, movement_id: proposed.movement.movementId } }, proposed.stateVersion);

/** This phone stops being the computer's Companion there; it stays paired. */
export const giveUpGrant = (hostRef: string) => hostCall(hostRef, { command: "give_up_grant" });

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
