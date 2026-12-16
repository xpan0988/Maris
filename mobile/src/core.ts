import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** What the phone's core reports when a call fails. */
export type Problem = { code: string; message: string };

export function problemOf(reason: unknown): Problem {
  if (reason && typeof reason === "object" && "message" in reason) return reason as Problem;
  return { code: "phone_unknown", message: String(reason) };
}

export type HostSummary = { hostRef: string; name: string; connected: boolean; unlocked: boolean };

export type PhoneStatus = {
  hostRef: string;
  /** The Companion key's fingerprint, which a computer shows when its user grants this phone. */
  fingerprint: string;
  /** A software key stands in for Face ID (simulator). */
  softwareKey: boolean;
  hosts: HostSummary[];
};

export type Paired = { hostRef: string; name: string; fingerprint: string };

export type SessionOpened = { notAfter: number; grantId: string; stepUpPolicy: Record<string, boolean> };

export type AttentionItem = {
  id: string;
  kind: "request" | "approval" | "finished" | "failed" | "unknown" | string;
  taskId: string;
  agent: string;
  place?: string;
  fromHostRef?: string;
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
export const unlockHost = (hostRef: string) => invoke<SessionOpened>("unlock_host", { hostRef });
export const lockHosts = () => invoke<void>("lock_hosts");
export const forgetHost = (hostRef: string) => invoke<void>("forget_host", { hostRef });

/** One command to a Host (`CompanionCommandV1` as JSON). */
export function hostCall<T = unknown>(hostRef: string, command: unknown, stateVersion?: string) {
  return invoke<T>("host_call", { hostRef, command, stateVersion: stateVersion ?? null });
}

export const attention = (hostRef: string) => hostCall<Attention>(hostRef, { command: "attention" });
export const listShared = (hostRef: string) => hostCall<{ items: SharedItem[]; version: string }>(hostRef, { command: "list_shared" });
export const shareText = (hostRef: string, text: string, copyToClipboard: boolean) =>
  hostCall(hostRef, { command: "share_text", args: { text, copy_to_clipboard: copyToClipboard } });
export const fetchShared = (hostRef: string, itemId: string) =>
  hostCall<{ item: SharedItem; text?: string }>(hostRef, { command: "fetch_shared", args: { item_id: itemId } });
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

/** What a Host said changed: read again. `closed`: the link ended. */
export type HostEvent = { hostRef: string; kind: "attention" | "shared" | "closed"; version?: string };

export function onHostEvent(handle: (event: HostEvent) => void): Promise<UnlistenFn> {
  return listen<HostEvent>("host-event", (event) => handle(event.payload));
}
