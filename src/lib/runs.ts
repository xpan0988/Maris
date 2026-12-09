import { invoke } from "@tauri-apps/api/core";

/** Agent runs this user starts on this device (`src-tauri/src/runs.rs`) and
 * the sessions they may read (`src-tauri/src/sources.rs`). Maris passes the
 * user's settings to each Agent's own mechanisms and gives a run read-only
 * access to sessions the user attached; it approves nothing, summarises
 * nothing and coordinates nothing. */

export type AgentProvider = "codex" | "claude_code";

export function providerLabel(provider: AgentProvider | string): string {
  return provider === "claude_code" ? "Claude Code" : provider === "codex" ? "Codex" : provider;
}

/** Native permission, sandbox and approval settings a run passes to its
 * Agent. Maris approves nothing itself. */
export interface ExecutionProfile {
  name: string;
  claude: {
    permissionMode?: string;
    allow?: string[];
    deny?: string[];
    sandbox?: boolean;
    sandboxAutoAllow?: boolean;
    allowedDomains?: string[];
    allowWrite?: string[];
  };
  codex: {
    approvalPolicy?: string;
    approvalsReviewer?: string;
    sandbox?: string;
    networkAccess?: boolean;
    writableRoots?: string[];
  };
}

/** The user's authorised default for every run they start here. */
export interface ExecutionDefault {
  profile: ExecutionProfile;
  authorizedAt: number;
}

/** What a profile passes to each Agent, in plain lines, for consent before
 * anything is stored. */
export function describeProfile(profile: ExecutionProfile, provider: AgentProvider): string[] {
  if (provider === "claude_code") {
    const claude = profile.claude;
    const lines: string[] = [];
    if (claude.permissionMode) lines.push(`Permission mode: ${claude.permissionMode}${claude.permissionMode === "auto" ? " (a classifier's judgement, not a boundary)" : ""}`);
    if (claude.sandbox) lines.push(`Sandbox on: commands write only in the run's folder${(claude.allowWrite ?? []).length ? ` and ${(claude.allowWrite ?? []).join(", ")}` : ""}; network to ${(claude.allowedDomains ?? []).length ? (claude.allowedDomains ?? []).join(", ") : "no host"}${claude.sandboxAutoAllow ? "; sandboxed commands run without a prompt" : ""}`);
    if ((claude.allow ?? []).length) lines.push(`Allowed: ${(claude.allow ?? []).join(", ")}`);
    if ((claude.deny ?? []).length) lines.push(`Denied: ${(claude.deny ?? []).join(", ")}`);
    return lines.length ? lines : ["Nothing passed: Claude Code's own settings; a headless turn declines what would prompt."];
  }
  const codex = profile.codex;
  const lines: string[] = [];
  if (codex.sandbox) lines.push(`Sandbox: ${codex.sandbox}${(codex.writableRoots ?? []).length ? ` (also writes ${(codex.writableRoots ?? []).join(", ")})` : ""}; network ${codex.networkAccess ? "on" : "off"}`);
  if (codex.approvalPolicy) lines.push(`Approvals: ${codex.approvalPolicy}${codex.approvalsReviewer === "auto_review" ? ", decided by Codex's auto-review (a model's judgement, not a boundary)" : codex.approvalsReviewer === "user" ? ", asked of you" : ""}`);
  return lines.length ? lines : ["Nothing passed: Codex's own configuration."];
}

export function listExecutionPresets(): Promise<ExecutionProfile[]> {
  return invoke("list_execution_presets");
}

export function getExecutionDefault(): Promise<ExecutionDefault | null> {
  return invoke("get_execution_default");
}

/** Authorises (`confirmed`, after the user saw what it passes) or revokes
 * (`profile` null) the default. */
export function setExecutionDefault(profile: ExecutionProfile | null, confirmed: boolean): Promise<ExecutionDefault | null> {
  return invoke("set_execution_default", { profile, confirmed });
}

export function listCodexNetworkFolders(): Promise<Array<[string, number]>> {
  return invoke("list_codex_network_folders");
}

export function setCodexNetworkFolder(folder: string, allow: boolean, confirmed: boolean): Promise<void> {
  return invoke("set_codex_network_folder", { folder, allow, confirmed });
}

export interface NotificationSettings { local: boolean; command: string[]; includeDetails: boolean }

export function getNotificationSettings(): Promise<NotificationSettings> {
  return invoke("get_notification_settings");
}

export function setNotificationSettings(settings: NotificationSettings): Promise<void> {
  return invoke("set_notification_settings", { settings });
}

/** Sends a test through the chosen channels; what failed. */
export function testNotification(): Promise<string[]> {
  return invoke("test_notification");
}

/** Where an attached session is. */
export type SourceLocation =
  | { kind: "local"; folder: string }
  | { kind: "remote"; roomId: string; hostRef: string; deviceLabel: string; scopeRef: string; folderLabel: string };

/** A session a conversation's Agent may read, by its id (S1, S2, …). */
export interface Source {
  id: string;
  provider: AgentProvider;
  sessionId: string;
  title: string;
  location: SourceLocation;
  attachedAt: number;
}

export interface SourceInput {
  provider: AgentProvider;
  sessionId: string;
  title: string;
  location: SourceLocation;
}

/** At most this many sessions per conversation. */
export const MAX_SOURCES = 8;

/** A conversation the grant belongs to: one Agent in one folder, on this
 * device (`host` absent) or on a paired device, where `workspace` is the
 * folder's share reference (or its full path there). The grant is kept on
 * this device either way; a turn there reads through this device. */
export interface ConversationHost { roomId: string; hostRef: string }

export function listConversationSources(provider: AgentProvider, workspace: string, host: ConversationHost | null = null): Promise<Source[]> {
  return invoke("list_conversation_sources", { provider, workspace, host });
}

export function attachConversationSource(provider: AgentProvider, workspace: string, source: SourceInput, host: ConversationHost | null = null): Promise<Source[]> {
  return invoke("attach_conversation_source", { provider, workspace, host, source });
}

/** Detaches one source (`id`), or every source of the conversation. */
export function detachConversationSource(provider: AgentProvider, workspace: string, id: string | null, host: ConversationHost | null = null): Promise<Source[]> {
  return invoke("detach_conversation_source", { provider, workspace, host, id });
}

/** That a conversation continues a session (Continue with…), as this
 * device recorded it. */
export interface Lineage {
  id: string;
  at: number;
  /** The continuing Agent. */
  provider: AgentProvider;
  /** Where it runs, as the user chose it. */
  place: string;
  /** Its native session, once a turn on this device named it. */
  sessionId: string | null;
  /** The session it continues. */
  source: Source;
}

export interface SessionLineage { continues: Lineage[]; continuedIn: Lineage[] }

/** Continue with…: attaches `source` to the chosen conversation and records
 * that it continues it. `place` names where, for the lineage shown. */
export function continueSessionWith(provider: AgentProvider, workspace: string, host: ConversationHost | null, place: string, source: SourceInput): Promise<Source[]> {
  return invoke("continue_session_with", { provider, workspace, host, place, source });
}

export function getSessionLineage(provider: AgentProvider, sessionId: string): Promise<SessionLineage> {
  return invoke("get_session_lineage", { provider, sessionId });
}

export function getConversationLineage(provider: AgentProvider, workspace: string, host: ConversationHost | null = null): Promise<Lineage | null> {
  return invoke("get_conversation_lineage", { provider, workspace, host });
}

/** Where a source is, in words. */
export function sourcePlace(source: Source): string {
  return source.location.kind === "local"
    ? `${folderName(source.location.folder)} on this device`
    : `${source.location.folderLabel} on ${source.location.deviceLabel}`;
}

export function folderName(workspace: string): string {
  const parts = workspace.split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? workspace;
}
