import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { CodexNetworkFolders, ExecutionDefaultSettings, NotificationSettingsSection } from "./ExecutionProfiles";
import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { readAppearance, saveAppearance, type Appearance } from "../../lib/appearance";
import { isApplePlatform, readEnterKeyMode, saveEnterKeyMode, type EnterKeyMode } from "../../lib/composerKeys";
import {
  authorizeSearchFolder,
  checkForUpdates,
  copyLastError,
  listAuthorizedSearchFolders,
  listNativeAgentCapabilities,
  readNativeAgentDefaults,
  listRooms,
  openLogsFolder,
  revealInFolder,
  revokeAuthorizedSearchFolder,
  updateConfig,
} from "../../lib/tauri";
import type { AuthorizedSearchFolder, NativeAgentCapability, NativeAgentConfig } from "../../lib/tauri";
import { agentConfigLine, presentAgentConfig } from "../../lib/nativeAgentConfig";
import type { AppConfig, RoomInfo } from "../../lib/types";
import { CompanionsSettings } from "./CompanionsSettings";
import { DeviceTrustSettings } from "./DeviceTrustSettings";
import { InternetSettings } from "./InternetSettings";
import { KnownDevicesSettings } from "./KnownDevicesSettings";
import { CLAUDE_CODE_AGENT_ID, DSH_AGENT_ID } from "./AgentTaskLifecycle";
import { availabilityCopy } from "./NativeAgentPanel";
import { SessionReadingSettings } from "./SessionReadingSettings";
import { ThisDeviceSettings } from "./ThisDeviceSettings";
import { FullAccessSettings } from "./FullAccessSettings";
import { Badge, Dot, Icon, ListRow, Notice, Segmented, Switch, type IconName } from "./ui";
import { bridgeCode } from "./workspaceViewModel";
import type { NavigateWorkspace, WorkspaceRoute } from "./workspaceTypes";

export type SettingsRoute = Extract<WorkspaceRoute, `settings${string}`>;

/** Device-wide settings only. What belongs to one Bridge (its connection,
 * devices, and what it is allowed here) is in that Bridge's details. */
const SECTIONS: ReadonlyArray<{ route: SettingsRoute; label: string; icon: IconName }> = [
  { route: "settings", label: "General", icon: "settings" },
  { route: "settings-this-device", label: "This device", icon: "device" },
  { route: "settings-devices", label: "Devices & trust", icon: "shield" },
  { route: "settings-permissions", label: "Permissions", icon: "key" },
  { route: "settings-agents", label: "Agents", icon: "agent" },
  { route: "settings-advanced", label: "Advanced", icon: "terminal" },
  { route: "settings-about", label: "About", icon: "info" },
];

interface SettingsProps {
  route: SettingsRoute;
  config: AppConfig;
  onNavigate: NavigateWorkspace;
  onConfigChange: (config: AppConfig) => void;
  menuButton?: ReactNode;
}

export function SettingsScreen({ route, config, onNavigate, onConfigChange, menuButton }: SettingsProps) {
  const section = SECTIONS.find((candidate) => candidate.route === route) ?? SECTIONS[0];
  return <section className="page" aria-label="Settings">
    {menuButton ? <header className="page-header narrow-only">{menuButton}<div className="page-header-main"><h1>Settings</h1></div></header> : null}
    <div className="settings">
      <nav className="settings-nav" aria-label="Settings sections">
        {SECTIONS.map((candidate) => <button key={candidate.route} type="button" className={`nav-item${candidate.route === section.route ? " active" : ""}`} aria-current={candidate.route === section.route ? "page" : undefined} onClick={() => onNavigate(candidate.route)}><Icon name={candidate.icon} />{candidate.label}</button>)}
      </nav>
      <div className="settings-content"><div className="content">
        <h1>{section.label}</h1>
        {section.route === "settings" ? <GeneralSettings config={config} onConfigChange={onConfigChange} /> : null}
        {section.route === "settings-this-device" ? <ThisDeviceSettings /> : null}
        {section.route === "settings-devices" ? <><DeviceTrustSettings /><KnownDevicesSettings /><CompanionsSettings /></> : null}
        {section.route === "settings-permissions" ? <PermissionsSettings /> : null}
        {section.route === "settings-agents" ? <AgentSettings /> : null}
        {section.route === "settings-advanced" ? <AdvancedSettings config={config} onConfigChange={onConfigChange} /> : null}
        {section.route === "settings-about" ? <AboutSettings config={config} /> : null}
      </div></div>
    </div>
  </section>;
}

type SavedConfigKey = "save_received_files_to_inbox" | "save_received_images_to_inbox";

function GeneralSettings({ config, onConfigChange }: { config: AppConfig; onConfigChange: (config: AppConfig) => void }) {
  const [appearance, setAppearance] = useState<Appearance>(readAppearance);
  const [enterMode, setEnterMode] = useState<EnterKeyMode>(readEnterKeyMode);
  const enter = isApplePlatform() ? "Return" : "Enter";
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function save(next: AppConfig) {
    if (pending) return;
    setPending(true); setError(null);
    try { onConfigChange(await updateConfig(next)); }
    catch (nextError) { setError(nextError instanceof Error ? nextError.message : String(nextError)); }
    finally { setPending(false); }
  }

  async function chooseFolder() {
    const chosen = await open({ directory: true, multiple: false });
    if (typeof chosen === "string") await save({ ...config, inbox_dir: chosen });
  }

  const toggle = (key: SavedConfigKey, value: boolean) => void save({ ...config, [key]: value });

  return <>
    <section className="section">
      <div className="card">
        <div className="setting-row"><span><strong>Appearance</strong><small>Light, dark, or follow the system.</small></span>
          <Segmented label="Appearance" value={appearance} onChange={(value) => { setAppearance(value); saveAppearance(value); }} options={[{ value: "system", label: "System" }, { value: "light", label: "Light" }, { value: "dark", label: "Dark" }]} /></div>
        <div className="setting-row"><span><strong>{enter} key in messages</strong><small>{enterMode === "send" ? `${enter} sends; Shift+${enter} adds a line.` : `${enter} adds a line; ${isApplePlatform() ? "⌘" : "Ctrl+"}${enter} sends.`} An input method's {enter} only confirms its text.</small></span>
          <Segmented label={`${enter} key in messages`} value={enterMode} onChange={(value) => { setEnterMode(value); saveEnterKeyMode(value); }} options={[{ value: "send", label: "Sends" }, { value: "newline", label: "Adds a line" }]} /></div>
        <div className="setting-row"><span><strong>Global shortcut</strong><small>Opens Maris from anywhere.</small></span><span className="value mono">{config.shortcut}</span></div>
      </div>
    </section>
    <section className="section" aria-label="Receiving">
      <div className="section-head"><h2>Receiving</h2><p>Where text and files other devices send you are kept.</p></div>
      <div className="card">
        <div className="setting-row"><span><strong>Receiving folder</strong><small className="mono">{config.inbox_dir ?? "Maris's default Inbox folder"}</small></span>
          <span className="row">{config.inbox_dir ? <button type="button" className="btn btn-sm" onClick={() => void revealInFolder(config.inbox_dir!)}><Icon name="folder" small />Open</button> : null}
            <button type="button" className="btn btn-sm" disabled={pending} onClick={() => void chooseFolder()}>Change…</button>
            {config.inbox_dir ? <button type="button" className="btn btn-sm" disabled={pending} onClick={() => void save({ ...config, inbox_dir: null })}>Use default</button> : null}</span></div>
        <div className="setting-row"><span><strong>Save received files</strong><small>Off: received files stay in Maris's temporary storage instead of the receiving folder.</small></span><Switch label="Save received files" checked={config.save_received_files_to_inbox} disabled={pending} onChange={(value) => toggle("save_received_files_to_inbox", value)} /></div>
        <div className="setting-row"><span><strong>Save received images</strong><small>Off: received images stay in Maris's temporary storage instead of the receiving folder.</small></span><Switch label="Save received images" checked={config.save_received_images_to_inbox} disabled={pending} onChange={(value) => toggle("save_received_images_to_inbox", value)} /></div>
      </div>
      {error ? <p className="error-text" role="alert">{error}</p> : null}
    </section>
    <InternetSettings />
  </>;
}

function PermissionsSettings() {
  return <>
    <p className="muted" style={{ marginBottom: "var(--space-6)" }}>What other devices may do on this device, across all Bridges, and only you can give or revoke any of it. Full Access lets one paired device control this one without anyone here; shared workspaces let a device see sessions and ask to run agents in one folder, each run waiting for your Accept. Both are given from inside their Bridge (Bridge details); here you can see and end every one. A trusted device without either can do none of this.</p>
    <FullAccessSettings />
    <SessionReadingSettings />
    <SharedSearchFolders />
  </>;
}

/** Folders this device's user shares for other Bridge devices' file search.
 * Sharing a folder lets a connected device find files in it by name and
 * request one; it never lets that device browse, change or delete anything,
 * and nothing it or an Agent sends can add a folder here. */
function SharedSearchFolders() {
  const [folders, setFolders] = useState<AuthorizedSearchFolder[] | null>(null);
  const [bridges, setBridges] = useState<RoomInfo[]>([]);
  const [bridgeId, setBridgeId] = useState("");
  const [adding, setAdding] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void listAuthorizedSearchFolders().then(setFolders).catch(() => setFolders([]));
    void listRooms().then((rooms) => setBridges(rooms.filter((room) => room.status === "active"))).catch(() => setBridges([]));
  }, []);
  const bridgeName = (id: string | null) => {
    const bridge = bridges.find((room) => room.id === id);
    return bridge ? `Bridge ${bridgeCode(bridge)}${bridge.peer_device_name ? ` (${bridge.peer_device_name})` : ""}` : id ? "an ended Bridge" : null;
  };
  async function add() {
    if (!bridgeId) { setError("Choose the Bridge whose devices may search the folder."); return; }
    setPending(true); setError(null);
    try {
      const chosen = await open({ directory: true, multiple: false });
      if (typeof chosen !== "string") return;
      await authorizeSearchFolder(chosen, bridgeId);
      setFolders(await listAuthorizedSearchFolders());
      setAdding(false);
    } catch (nextError) {
      setError(nextError instanceof Error ? nextError.message : String(nextError));
    } finally { setPending(false); }
  }
  async function remove(folderId: string) {
    setPending(true); setError(null);
    try { setFolders(await revokeAuthorizedSearchFolder(folderId)); }
    catch (nextError) { setError(nextError instanceof Error ? nextError.message : String(nextError)); }
    finally { setPending(false); }
  }
  return <section className="section" aria-label="Shared search folders">
    <div className="section-head"><h2>Shared search folders</h2><p>Devices on the chosen Bridge can find files in a shared folder by name and ask for one. Other Bridges cannot. Nothing in the folder is changed or deleted, and burning the Bridge ends the share.</p></div>
    <div className="card">
      <div className="list">
        {folders === null ? <p className="list-empty">Checking…</p> : folders.length === 0 ? <p className="list-empty">No shared folders. Other devices cannot search this device. Downloads, Desktop, Documents and other places are never searchable until you share a specific folder here for one Bridge.</p> : folders.map((folder) => <ListRow key={folder.folderId} leading={<Icon name="folder" />} title={folder.displayName} meta={<>{folder.bridgeId ? `Shared with ${bridgeName(folder.bridgeId)}` : "Shared before Bridge scoping. Not searched; stop sharing and share it with one Bridge."}{folder.bridgeId && folder.unavailable ? " · moved or replaced; not searched" : ""}</>} side={<button type="button" className="btn btn-danger btn-sm" disabled={pending} onClick={() => void remove(folder.folderId)}>Stop sharing</button>} />)}
      </div>
      {adding ? <div className="add-form">
        <strong>Share a folder</strong>
        <div className="row-wrap">
          <select className="select" value={bridgeId} onChange={(event) => setBridgeId(event.target.value)} disabled={pending || bridges.length === 0} aria-label="Bridge to share with"><option value="">{bridges.length ? "Share with which Bridge?" : "No active Bridge"}</option>{bridges.map((bridge) => <option key={bridge.id} value={bridge.id}>Bridge {bridgeCode(bridge)}{bridge.peer_device_name ? ` · ${bridge.peer_device_name}` : ""}</option>)}</select>
          <button type="button" className="btn btn-primary" disabled={pending || !bridgeId} onClick={() => void add()}><Icon name="folder" small />Choose folder and share…</button>
        </div>
        <div className="row"><span className="spacer" /><button type="button" className="btn btn-sm" disabled={pending} onClick={() => setAdding(false)}>Cancel</button></div>
      </div> : <footer className="card-footer"><button type="button" className="btn btn-sm" onClick={() => setAdding(true)}><Icon name="plus" small />Share a folder…</button></footer>}
    </div>
    {error ? <p className="error-text" role="alert">{error}</p> : null}
  </section>;
}

function AgentSettings() {
  const [capabilities, setCapabilities] = useState<NativeAgentCapability[] | null>(null);
  const [checking, setChecking] = useState(false);
  // Each Agent's native default, read only. A newer look (or leaving the
  // screen) makes an older answer irrelevant: it is dropped, never shown.
  const [defaults, setDefaults] = useState<NativeAgentConfig[] | null>(null);
  const [defaultsProblem, setDefaultsProblem] = useState<string | null>(null);
  const look = useRef(0);
  useEffect(() => () => { look.current += 1; }, []);
  async function check() {
    setChecking(true);
    const mine = ++look.current;
    void readNativeAgentDefaults()
      .then((read) => { if (look.current === mine) { setDefaults(read); setDefaultsProblem(null); } })
      .catch((error) => { if (look.current === mine) { setDefaults([]); setDefaultsProblem(error instanceof Error ? error.message : String(error)); } });
    try { setCapabilities(await listNativeAgentCapabilities()); } catch { setCapabilities([]); } finally { setChecking(false); }
  }
  useEffect(() => { void check(); }, []);
  const configRow = (agent: NativeAgentConfig["agent"]) => {
    if (defaults === null) return <small className="subtle">Reading its model configuration…</small>;
    const config = defaults.find((candidate) => candidate.agent === agent);
    const shown = presentAgentConfig(config, defaultsProblem ?? "Not reported.");
    return <small title={shown.detail}>{agentConfigLine(config)} <span className="subtle">· native default, read only.{shown.complete ? "" : ` ${config?.note ?? defaultsProblem ?? "Not reported."}`}</span></small>;
  };
  const codex = capabilities?.find((capability) => capability.agentId === "agent.coding.codex");
  const dsh = capabilities?.find((capability) => capability.agentId === DSH_AGENT_ID);
  const claude = capabilities?.find((capability) => capability.agentId === CLAUDE_CODE_AGENT_ID);
  return <>
    <section className="section" aria-label="Native Agents on this device">
      <div className="section-head-row"><div className="section-head"><h2>On this device</h2><p>Native Agents keep their own sign-in, model, tools, sandbox and context. Maris only starts them, moves files when you approve, and reports what they return. The model and reasoning shown are what each Agent itself reports for a new task outside any project folder; change them in the Agent's own settings.</p></div>
        <button type="button" className="btn btn-sm" disabled={checking} onClick={() => void check()}><Icon name="refresh" small />{checking ? "Checking…" : "Check again"}</button></div>
      <div className="card">
        <div className="setting-row"><span><strong>GPT · Codex</strong><small>{capabilities === null ? "Checking…" : availabilityCopy(codex ? { state: codex.state, reason: codex.reason, detail: codex.detail, backend: codex.backend } : { state: "unavailable" }, null, false)}</small>{configRow("codex")}</span>
          {capabilities === null ? <Dot pulse /> : <Badge tone={codex?.state === "available" ? "ok" : "warn"}>{codex?.state === "available" ? "Available" : codex?.state === "incompatible" ? "Needs update" : "Unavailable"}</Badge>}</div>
        <div className="setting-row"><span><strong>DeepSeek · DSH</strong><small>{capabilities === null ? "Checking…" : availabilityCopy(dsh ?? { state: "unavailable" }, null, false, DSH_AGENT_ID)}</small>{configRow("dsh")}</span>
          {capabilities === null ? <Dot pulse /> : <Badge tone={dsh?.state === "available" ? "ok" : "warn"}>{dsh?.state === "available" ? "Available" : dsh?.state === "incompatible" ? "Incompatible" : "Unavailable"}</Badge>}</div>
        <div className="setting-row"><span><strong>Claude · Claude Code</strong><small>{capabilities === null ? "Checking…" : availabilityCopy(claude ? { state: claude.state, reason: claude.reason, detail: claude.detail } : { state: "unavailable" }, null, false, CLAUDE_CODE_AGENT_ID)} Runs here, or for a paired device in a folder you share with it, after your Accept or under its Full Access.</small>{configRow("claude_code")}</span>
          {capabilities === null ? <Dot pulse /> : <Badge tone={claude?.state === "available" ? "ok" : "warn"}>{claude?.state === "available" ? "Available" : claude?.state === "incompatible" ? "Needs update" : "Unavailable"}</Badge>}</div>
      </div>
    </section>
    <section className="section" aria-label="Approvals">
      <div className="section-head"><h2>Approvals</h2></div>
      <div className="card">
        <div className="setting-row"><span><strong>Agent requests from other devices</strong><small>Each native Agent request waits for your Accept on this device, unless you gave the requesting device Full Access (Settings → Permissions).</small></span><span className="value">Reviewed unless Full Access</span></div>
        <div className="setting-row"><span><strong>Developer Mode terminals</strong><small>Each terminal request needs a separate Accept on the device it opens on, unless that device gave the requester Full Access.</small></span><span className="value">Reviewed unless Full Access</span></div>
      </div>
    </section>
    <ExecutionDefaultSettings />
    <CodexNetworkFolders />
    <Availability />
    <NotificationSettingsSection />
  </>;
}

function Availability() {
  type Options = { login: boolean; awake: boolean; prompts: boolean | null };
  const [options, setOptions] = useState<Options | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const load = (change: Partial<Options>) => {
    setBusy(true);
    setError("");
    void invoke<Options | null>("host_availability", change).then(setOptions)
      .catch(reason => setError(String(reason))).finally(() => setBusy(false));
  };
  useEffect(() => { load({}); }, []);
  if (!options && !error) return null;
  return <section className="section">
    <div className="section-head"><h2>Host availability</h2></div>
    <div className="card">
      {options && <>
        {options.prompts !== null && <label className="setting-row"><span>Review Claude Code Bash requests<small>For new Maris conversation turns on this Mac. Approve or deny a single command within two minutes from this computer or its unlocked Companion. Native policy applies if no answer reaches Claude.</small></span><input type="checkbox" disabled={busy} checked={options.prompts} onChange={e => load({ prompts: e.target.checked })} /></label>}
        <label className="setting-row">Start Maris at login<input type="checkbox" disabled={busy} checked={options.login} onChange={e => load({ login: e.target.checked })} /></label>
        <label className="setting-row"><span>Prevent automatic idle sleep during Agent turns<small>Applies to the next turns Maris runs here. Closing the lid or putting this computer to sleep can still interrupt access.</small></span><input type="checkbox" disabled={busy} checked={options.awake} onChange={e => load({ awake: e.target.checked })} /></label>
      </>}
      {error && <p role="alert">{error}</p>}
    </div>
  </section>;
}

function AdvancedSettings({ config, onConfigChange }: { config: AppConfig; onConfigChange: (config: AppConfig) => void }) {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);

  async function saveConfig(next: AppConfig) {
    if (pending) return;
    setPending(true); setError(null);
    try { onConfigChange(await updateConfig(next)); }
    catch (nextError) { setError(nextError instanceof Error ? nextError.message : String(nextError)); }
    finally { setPending(false); }
  }

  const setDevTools = (value: boolean) => saveConfig({ ...config, dev_tools_enabled: value });

  async function copyError() {
    try {
      const last = await copyLastError();
      setCopied(last ? "Copied the last error." : "No error recorded.");
    } catch (nextError) { setCopied(nextError instanceof Error ? nextError.message : String(nextError)); }
  }

  return <>
    <section className="section">
      <div className="card">
        <div className="setting-row"><span><strong>Developer tools</strong><small>Lets the transfer window and internet congestion control overrides in Maris's configuration take effect. It does not affect Developer Mode terminals, which always need the other device's Accept.</small></span><Switch label="Developer tools" checked={config.dev_tools_enabled} disabled={pending} onChange={(value) => void setDevTools(value)} /></div>
        <div className="setting-row"><span><strong>Transfer grouping</strong><small>How many small files are sent together. Dynamic adapts to the connection.</small></span>
          <select className="select select-sm" style={{ width: "auto" }} value={config.micro_flow_group_mode} disabled={pending} onChange={(event) => void saveConfig({ ...config, micro_flow_group_mode: event.target.value as AppConfig["micro_flow_group_mode"] })} aria-label="Transfer grouping"><option value="dynamic">Dynamic</option><option value="fixed">Fixed</option></select></div>
        <div className="setting-row"><span><strong>Transfer window</strong><small>{config.dev_tools_enabled ? "Chunks in flight per transfer. Automatic lets Maris tune it." : "Chunks in flight per transfer. Turn on Developer tools to override Maris's automatic tuning."}</small></span>
          <select className="select select-sm" style={{ width: "auto" }} value={config.transfer_window_override ? String(config.transfer_window_override) : "auto"} disabled={pending || !config.dev_tools_enabled} onChange={(event) => void saveConfig({ ...config, transfer_window_override: event.target.value === "auto" ? null : Number(event.target.value) })} aria-label="Transfer window"><option value="auto">Automatic</option>{[1, 2, 4, 8, 12, 16].map((value) => <option key={value} value={value}>{value}</option>)}</select></div>
        <div className="setting-row"><span><strong>Internet congestion control</strong><small>{config.dev_tools_enabled ? "How this device paces what it sends across the internet. BBRv3 is experimental: in emulation it kept throughput under packet loss and kept relay queues short; it has not been measured on real networks. Changing it reconnects internet connectivity, which interrupts transfers across the internet." : "How this device paces what it sends across the internet. Turn on Developer tools to try BBRv3."}</small></span>
          <select className="select select-sm" style={{ width: "auto" }} value={config.internet_congestion_control ?? "default"} disabled={pending || !config.dev_tools_enabled} onChange={(event) => void saveConfig({ ...config, internet_congestion_control: event.target.value === "bbr3" ? "bbr3" : null })} aria-label="Internet congestion control"><option value="default">Default (Cubic)</option><option value="bbr3">BBRv3 (experimental)</option></select></div>
      </div>
      {error ? <p className="error-text" role="alert">{error}</p> : null}
    </section>
    <section className="section">
      <div className="section-head"><h2>Diagnostics</h2><p>For reporting a problem. Logs stay on this device until you share them.</p></div>
      <div className="card">
        <div className="setting-row"><span><strong>Logs</strong><small>Open the folder with Maris's logs.</small></span><button type="button" className="btn btn-sm" onClick={() => void openLogsFolder().catch(() => undefined)}><Icon name="folder" small />Open</button></div>
        <div className="setting-row"><span><strong>Last error</strong><small>{copied ?? "Copy the most recent error to the clipboard."}</small></span><button type="button" className="btn btn-sm" onClick={() => void copyError()}><Icon name="copy" small />Copy</button></div>
      </div>
    </section>
  </>;
}

function AboutSettings({ config }: { config: AppConfig }) {
  return <section className="section">
    <div className="card">
      <div className="setting-row"><span><strong>Version</strong></span><span className="value mono">{config.app_version}</span></div>
      <div className="setting-row"><span><strong>Application data</strong><small className="mono">{config.app_data_path || "—"}</small></span>{config.app_data_path ? <button type="button" className="btn btn-sm" onClick={() => void revealInFolder(config.app_data_path)}><Icon name="folder" small />Reveal</button> : null}</div>
      <div className="setting-row"><span><strong>Updates</strong><small>Opens the Maris releases page.</small></span><button type="button" className="btn btn-sm" onClick={() => void checkForUpdates().catch(() => undefined)}>Check for updates</button></div>
    </div>
    <Notice tone="neutral">Native Agents own their workspace, sign-in, tools, sandbox and context. Maris manages movement, authority, effects, completion and what it observes of their lifecycle.</Notice>
  </section>;
}
