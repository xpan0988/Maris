//! Runs: what this device's user sets for the Agent runs they start here,
//! and what Maris tells them about those runs.
//!
//! - The default execution profile (`native_agent::execution_profile`):
//!   once authorised, every Codex or Claude Code turn this user starts on
//!   this device passes it (native approval policy, sandbox, permission
//!   mode, rules). Never `bypassPermissions` or `danger-full-access`.
//! - Network for Codex, per folder: only this user's grant for a folder
//!   turns it on, and only inside a sandbox the profile chose.
//! - Notifications (`notify`): a run ended, failed, or ended with its
//!   outcome unknown; it left commands that may still be running; it waits
//!   for a native approval. Sent when Maris's window is not in front. A
//!   notification grants nothing; answers happen in Maris or the Agent.
//! - Sources (`crate::sources`): the attached sessions' tools and pointer
//!   note ride on the turn.
//!
//! Nothing here schedules, routes or coordinates Agents: each run is one
//! turn this user started.

pub(crate) mod notify;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::host_runtime::HostRuntime;
use crate::native_agent::execution_profile::ExecutionProfileV1;
use crate::native_agent::sessions::{PROVIDER_CLAUDE_CODE, PROVIDER_CODEX};
use crate::native_agent::{
    NativeAgentTaskStateV1, NativeAgentTaskStatusV1, NativeSessionOptionsV1, TurnEndedV1,
};
use crate::storage::{self, AppPaths};

const TICK: Duration = Duration::from_secs(15);
/// How many ended runs wait to be seen; older ones are dropped.
const UNSEEN_KEPT: usize = 20;

/// The native Agent a run uses.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProviderV1 {
    Codex,
    ClaudeCode,
    Dsh,
}

impl ProviderV1 {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Dsh => crate::native_agent::sessions::PROVIDER_DSH,
            Self::Codex => PROVIDER_CODEX,
            Self::ClaudeCode => PROVIDER_CLAUDE_CODE,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Dsh => "DeepSeek",
            Self::Codex => "GPT",
            Self::ClaudeCode => "Claude",
        }
    }
}

pub(crate) fn family_name(agent_id: &str) -> &'static str {
    use crate::native_agent::*;
    match agent_id {
        DSH_CAPABILITY | DSH_SESSION_CAPABILITY => ProviderV1::Dsh.name(),
        CLAUDE_CODE_CONVERSATION_CAPABILITY | CLAUDE_CODE_SESSION_CAPABILITY => {
            ProviderV1::ClaudeCode.name()
        }
        CODEX_CAPABILITY_ID | CODEX_THREAD_CAPABILITY => ProviderV1::Codex.name(),
        _ => "Agent",
    }
}

/// This device's user's default profile, once authorised (stored; revoking
/// deletes it).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExecutionDefaultV1 {
    pub(crate) profile: ExecutionProfileV1,
    pub(crate) authorized_at: i64,
}

/// A run this user started here, while Maris follows it.
#[derive(Clone, Debug)]
struct LocalRunV1 {
    provider: ProviderV1,
    workspace: PathBuf,
    /// The grant key of the conversation it is a turn of, if the view named one.
    conversation: Option<String>,
}

/// A run that ended and that no device has opened since: the "seen" fact
/// of the Companion's attention list (mobile-product-definition.md §7.4).
/// Kept in memory, like the run itself: after a restart the Host no longer
/// knows the task, and the notification was sent when it ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct EndedRunV1 {
    pub(crate) task_id: String,
    pub(crate) place: String,
    pub(crate) agent: String,
    /// `finished`, `failed` or `unknown`, as the notification named it.
    pub(crate) kind: &'static str,
    pub(crate) ended_at: i64,
    /// Commands it started that may still be running.
    pub(crate) leftover_commands: usize,
    /// For a run this Host asked another device for: that device.
    pub(crate) host_ref: Option<String>,
}

/// How an end is named, and what it tells; nothing for a run its user
/// stopped.
fn end_kind(ended: &TurnEndedV1) -> Option<(&'static str, &'static str)> {
    let unknown = matches!(
        ended.code.as_deref(),
        Some("native_agent_outcome_unknown") | Some("native_agent_reconciliation_required")
    );
    match ended.state {
        NativeAgentTaskStateV1::Completed => Some(("finished", "The turn finished.")),
        NativeAgentTaskStateV1::Failed if ended.code.as_deref() == Some("native_agent_quota_exhausted") =>
            Some(("failed", "Quota exhausted. This session can be continued after the reset.")),
        NativeAgentTaskStateV1::Failed => Some(("failed", "The turn failed.")),
        NativeAgentTaskStateV1::Interrupted if unknown => Some((
            "unknown",
            "Maris cannot tell how the turn ended; its folder stays held until the Agent reports it. Stop it in Maris to end it.",
        )),
        _ => None,
    }
}

#[derive(Default)]
pub(crate) struct RunsV1 {
    paths: Option<AppPaths>,
    execution_default: Mutex<Option<ExecutionDefaultV1>>,
    codex_network_folders: Mutex<Vec<(PathBuf, i64)>>,
    notification_settings: Mutex<notify::NotificationSettingsV1>,
    local: Mutex<HashMap<String, LocalRunV1>>,
    /// Runs whose wait for a native approval was told already.
    told_waits: Mutex<HashSet<String>>,
    /// Ended runs not yet seen, oldest first.
    unseen: Mutex<VecDeque<EndedRunV1>>,
    /// Whether one of Maris's windows is in front (set by the shell).
    focused: AtomicBool,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

fn folder_name(workspace: &Path) -> String {
    workspace.file_name().map_or_else(
        || workspace.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl RunsV1 {
    pub(crate) fn with_paths(paths: AppPaths) -> AppResult<Self> {
        let execution_default = storage::load_execution_default(&paths)?
            .and_then(|json| serde_json::from_str::<ExecutionDefaultV1>(&json).ok())
            .filter(|default| default.profile.validate().is_ok());
        let codex_network_folders = storage::load_codex_network_folders(&paths)?
            .into_iter()
            .map(|(path, at)| (PathBuf::from(path), at))
            .collect();
        let notification_settings = storage::load_notification_settings(&paths)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        Ok(Self {
            paths: Some(paths),
            execution_default: Mutex::new(execution_default),
            codex_network_folders: Mutex::new(codex_network_folders),
            notification_settings: Mutex::new(notification_settings),
            ..Self::default()
        })
    }

    pub(crate) fn set_focused(&self, focused: bool) {
        self.focused.store(focused, Ordering::Relaxed);
    }

    // --- Execution profile ----------------------------------------------------

    pub(crate) fn execution_default(&self) -> Option<ExecutionDefaultV1> {
        self.execution_default.lock().clone()
    }

    /// Authorises (`Some`, after the user confirmed exactly what it passes)
    /// or revokes (`None`) the default every run this user starts here
    /// passes. It applies from the next turn.
    pub(crate) fn set_execution_default(
        &self,
        profile: Option<ExecutionProfileV1>,
        confirmed: bool,
    ) -> AppResult<Option<ExecutionDefaultV1>> {
        let default = match profile {
            Some(profile) => {
                profile.validate()?;
                if !confirmed {
                    return Err(AppError::InvalidInput(
                        "An execution profile is used only after you confirm what it lets the Agents do.".into(),
                    ));
                }
                Some(ExecutionDefaultV1 {
                    profile,
                    authorized_at: now(),
                })
            }
            None => None,
        };
        if let Some(paths) = self.paths.as_ref() {
            let json = default.as_ref().map(serde_json::to_string).transpose()?;
            storage::save_execution_default(paths, json.as_deref())?;
        }
        *self.execution_default.lock() = default.clone();
        Ok(default)
    }

    /// The profile a turn of `provider` in `workspace` passes: the default,
    /// with network for Codex where this user allowed it for that folder.
    pub(crate) fn profile_for(
        &self,
        provider: ProviderV1,
        workspace: &Path,
    ) -> Option<ExecutionProfileV1> {
        if provider == ProviderV1::Dsh {
            return None;
        }
        let mut profile = self.execution_default.lock().as_ref()?.profile.clone();
        if provider == ProviderV1::Codex
            && profile.codex.sandbox.is_some()
            && self.codex_network_grant(workspace).is_some()
        {
            profile.codex.network_access = true;
        }
        Some(profile)
    }

    /// The grant covering `workspace`, if any: the folder itself or one
    /// above it.
    fn codex_network_grant(&self, workspace: &Path) -> Option<(PathBuf, i64)> {
        self.codex_network_folders
            .lock()
            .iter()
            .filter(|(folder, _)| workspace.starts_with(folder))
            .max_by_key(|(folder, _)| folder.as_os_str().len())
            .cloned()
    }

    pub(crate) fn codex_network_folders(&self) -> Vec<(PathBuf, i64)> {
        self.codex_network_folders.lock().clone()
    }

    /// Lets Codex runs in `folder` (or inside it) reach the network from
    /// inside their sandbox, after the user confirmed that this is all
    /// outbound traffic; or (`allow` false) withdraws it. From the next turn.
    pub(crate) fn set_codex_network_folder(
        &self,
        folder: &str,
        allow: bool,
        confirmed: bool,
    ) -> AppResult<()> {
        let path = Path::new(folder);
        let canonical = if allow {
            let canonical = path
                .canonicalize()
                .map_err(|_| AppError::InvalidInput("That folder is unavailable.".into()))?;
            if !canonical.is_dir()
                || canonical.parent().is_none()
                || dirs::home_dir().is_some_and(|home| home == canonical)
            {
                return Err(AppError::InvalidInput(
                    "Choose a project folder, not the root or your home folder.".into(),
                ));
            }
            if !confirmed {
                return Err(AppError::InvalidInput(
                    "Network for Codex is turned on only after you confirm it lets Codex reach any host from that folder.".into(),
                ));
            }
            canonical
        } else {
            path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
        };
        let mut folders = self.codex_network_folders.lock();
        folders.retain(|(known, _)| *known != canonical);
        let at = allow.then(now);
        if let Some(at) = at {
            folders.push((canonical.clone(), at));
        }
        if let Some(paths) = self.paths.as_ref() {
            storage::save_codex_network_folder(paths, &canonical.to_string_lossy(), at)?;
        }
        Ok(())
    }

    // --- Notifications --------------------------------------------------------

    pub(crate) fn notification_settings(&self) -> notify::NotificationSettingsV1 {
        self.notification_settings.lock().clone()
    }

    pub(crate) fn set_notification_settings(
        &self,
        settings: notify::NotificationSettingsV1,
    ) -> AppResult<()> {
        settings.validate()?;
        if let Some(paths) = self.paths.as_ref() {
            storage::save_notification_settings(paths, &serde_json::to_string(&settings)?)?;
        }
        *self.notification_settings.lock() = settings;
        Ok(())
    }

    /// Sends `items` off every lock, unless a Maris window is in front.
    fn tell(&self, items: Vec<notify::NeedsYouV1>) {
        if items.is_empty() || self.focused.load(Ordering::Relaxed) {
            return;
        }
        let settings = self.notification_settings();
        std::thread::spawn(move || {
            for problem in notify::send(&settings, &items) {
                crate::logging::write_error_line(&format!(
                    "[pastey runs] event=notify problem={problem}"
                ));
            }
        });
    }

    pub(crate) fn track_session(&self, id: &str, workspace: PathBuf, provider: ProviderV1) {
        self.local.lock().insert(
            id.to_owned(),
            LocalRunV1 {
                provider,
                workspace,
                conversation: None,
            },
        );
    }

    /// The local runs still going: task, folder name and Agent. For the
    /// Companion's attention list, which asks each one's status.
    pub(crate) fn local_runs(&self) -> Vec<(String, String, String)> {
        self.local
            .lock()
            .iter()
            .map(|(task_id, run)| {
                (
                    task_id.clone(),
                    folder_name(&run.workspace),
                    run.provider.name().to_owned(),
                )
            })
            .collect()
    }

    /// Ended runs no device has opened yet, newest first.
    pub(crate) fn unseen(&self) -> Vec<EndedRunV1> {
        self.unseen.lock().iter().rev().cloned().collect()
    }

    /// The user opened `task_id`'s outcome, on the desk or on a phone: it
    /// leaves the attention list everywhere. True if it was waiting.
    pub(crate) fn seen(&self, task_id: &str) -> bool {
        let mut unseen = self.unseen.lock();
        let before = unseen.len();
        unseen.retain(|run| run.task_id != task_id);
        unseen.len() != before
    }

    /// Keeps an end until a device opens it, unless Maris is in front.
    fn wait_to_be_seen(&self, run: EndedRunV1) {
        if self.focused() {
            return;
        }
        let mut unseen = self.unseen.lock();
        unseen.retain(|known| known.task_id != run.task_id);
        unseen.push_back(run);
        while unseen.len() > UNSEEN_KEPT {
            unseen.pop_front();
        }
    }

    /// The end of a run this Host asked another device for (`host_ref`),
    /// in `place` there: it waits to be seen like a local one. The desk
    /// shows these runs itself and tells nothing more.
    fn remote_ended(&self, ended: &TurnEndedV1, place: String, agent_id: &str, host_ref: String) {
        let Some((kind, _)) = end_kind(ended) else {
            return;
        };
        self.wait_to_be_seen(EndedRunV1 {
            task_id: ended.task_id.clone(),
            place,
            agent: family_name(agent_id).to_owned(),
            kind,
            ended_at: now(),
            leftover_commands: 0,
            host_ref: Some(host_ref),
        });
    }

    /// Whether one of Maris's windows is in front: what it shows there, the
    /// user sees.
    pub(crate) fn focused(&self) -> bool {
        self.focused.load(Ordering::Relaxed)
    }

    /// What a run's end tells the user, if anything. Unless Maris is in
    /// front, the end also waits to be seen.
    fn ended(&self, ended: &TurnEndedV1, host_ref: &str) -> Vec<notify::NeedsYouV1> {
        self.told_waits.lock().remove(&ended.task_id);
        let Some(run) = self.local.lock().remove(&ended.task_id) else {
            return Vec::new();
        };
        let place = folder_name(&run.workspace);
        let agent = Some(run.provider.name().to_owned());
        let Some((kind, text)) = end_kind(ended) else {
            return Vec::new();
        };
        let link = Some(notify::item_link(
            host_ref,
            &format!("{kind}:{}", ended.task_id),
        ));
        let mut items = vec![notify::NeedsYouV1 {
            place: place.clone(),
            kind,
            agent: agent.clone(),
            text: text.to_owned(),
            link: link.clone(),
        }];
        let (open, labels) = ended
            .activity
            .as_ref()
            .map(|activity| activity.unfinished_commands())
            .unwrap_or_default();
        self.wait_to_be_seen(EndedRunV1 {
            task_id: ended.task_id.clone(),
            place: place.clone(),
            agent: run.provider.name().to_owned(),
            kind,
            ended_at: now(),
            leftover_commands: open,
            host_ref: None,
        });
        if open > 0 {
            let named = if labels.is_empty() {
                String::new()
            } else {
                format!(": {}", labels.join(", "))
            };
            items.push(notify::NeedsYouV1 {
                place,
                kind: "leftover",
                agent,
                text: format!("{open} command(s) it started may still be running{named}. Maris does not stop them."),
                link,
            });
        }
        items
    }
}

/// Starts a turn this device's user typed: in their conversation of
/// `provider` in `workspace`, with their default profile, and with the
/// tools and pointer note of the sessions attached to that conversation.
pub(crate) fn start_local_turn(
    runtime: &Arc<HostRuntime>,
    provider: ProviderV1,
    workspace: &Path,
    task: &str,
    new: bool,
    options: &NativeSessionOptionsV1,
    conversation_id: Option<&str>,
) -> AppResult<NativeAgentTaskStatusV1> {
    let workspace = workspace
        .canonicalize()
        .map_err(|_| AppError::InvalidInput("Native Agent workspace is unavailable.".into()))?;
    // Only the grant of exactly this conversation: none when the view named
    // no conversation.
    let key = conversation_id
        .map(crate::sources::conversation_key)
        .transpose()?;
    let place = crate::sources::ConversationPlaceV1::Local {
        folder: workspace.to_string_lossy().into_owned(),
    };
    let prepared = match &key {
        Some(key) => runtime
            .sources
            .prepare_turn(runtime, key, provider.id(), &place, new)?,
        None => None,
    };
    let task = match prepared
        .as_ref()
        .and_then(|prepared| prepared.note.as_deref())
    {
        Some(note) => format!("{note}{task}"),
        None => task.to_owned(),
    };
    let execution = runtime.runs.profile_for(provider, &workspace);
    let tools = prepared.as_ref().map(|prepared| &prepared.tools);
    let mut natives = runtime.native_agents.lock();
    let started = match provider {
        ProviderV1::Dsh => natives.start_dsh_turn(&workspace, &task, new, options, tools, None),
        ProviderV1::Codex => {
            natives.start_codex_turn(&workspace, &task, new, options, execution.as_ref(), tools)
        }
        ProviderV1::ClaudeCode => natives.start_claude_code_turn(
            &workspace,
            &task,
            new,
            options,
            execution.as_ref(),
            tools,
        ),
    };
    match (&started, &prepared) {
        (Ok(status), Some(prepared)) => runtime.sources.started(prepared, &status.task_id),
        (Err(_), Some(prepared)) => runtime.sources.not_started(prepared),
        _ => {}
    }
    if let Ok(status) = &started {
        runtime.runs.local.lock().insert(
            status.task_id.clone(),
            LocalRunV1 {
                provider,
                workspace,
                conversation: key,
            },
        );
    }
    started
}

/// Follows run ends (Source tokens end with their task; the user hears what
/// needs them) and, on a slow tick, runs that wait for a native approval.
pub(crate) fn start_listener(runtime: &Arc<HostRuntime>) {
    let (sender, receiver) = mpsc::channel::<TurnEndedV1>();
    runtime.native_agents.lock().set_turn_listener(sender);
    let weak = Arc::downgrade(runtime);
    std::thread::spawn(move || loop {
        let ended = match receiver.recv_timeout(TICK) {
            Ok(ended) => Some(ended),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let Some(runtime) = weak.upgrade() else { break };
        if let Some(ended) = ended {
            // A short turn may finish before its caller binds its Source token
            // and registers the run. Both starts hold this lock until then.
            let session = runtime
                .native_agents
                .lock()
                .local_task_native_session(&ended.task_id);
            runtime.sources.task_ended(&ended.task_id);
            // The session a turn of a continuing conversation ran in is that
            // continuation's (lineage).
            let run = runtime.runs.local.lock().get(&ended.task_id).cloned();
            if let Some(run) = run {
                if let (Some(session), Some(key)) = (session, run.conversation.as_deref()) {
                    runtime.sources.name_session(key, &session.session_id, None);
                }
            }
            let remote = runtime.native_agents.lock().remote_task(&ended.task_id);
            match remote {
                Some((_, host_ref, status))
                    if !runtime.runs.local.lock().contains_key(&ended.task_id) =>
                {
                    runtime.runs.remote_ended(
                        &ended,
                        status.workspace_name,
                        &status.agent_id,
                        host_ref,
                    );
                }
                _ => {
                    let items = runtime.runs.ended(&ended, runtime.local_host_ref.as_str());
                    runtime.runs.tell(items);
                }
            }
            continue;
        }
        let running: Vec<(String, LocalRunV1)> = runtime
            .runs
            .local
            .lock()
            .iter()
            .map(|(task_id, run)| (task_id.clone(), run.clone()))
            .collect();
        let waiting: Vec<_> = {
            let natives = runtime.native_agents.lock();
            running
                .into_iter()
                .filter_map(|(task_id, run)| {
                    let status = natives.task_status(&task_id).ok()?;
                    if status.state != crate::native_agent::NativeAgentTaskStateV1::Running
                        || status.code.as_deref()
                            != Some(crate::native_agent::AWAITING_NATIVE_DECISION_CODE)
                    {
                        return None;
                    }
                    let pending = status
                        .native_decisions
                        .iter()
                        .any(|d| d.state == crate::native_agent::NativeDecisionStateV1::Pending);
                    Some((task_id, run, if pending { "approval" } else { "waiting" }))
                })
                .collect()
        };
        let mut told = runtime.runs.told_waits.lock();
        told.retain(|id| waiting.iter().any(|(task, _, _)| task == id));
        let items: Vec<notify::NeedsYouV1> = waiting
            .into_iter()
            .filter(|(task_id, _, _)| told.insert(task_id.clone()))
            .map(|(task_id, run, kind)| notify::NeedsYouV1 {
                place: folder_name(&run.workspace),
                kind,
                agent: Some(run.provider.name().to_owned()),
                text: if kind == "approval" {
                    "Review the request in Maris."
                } else {
                    "Check the prompt in the Agent’s own client."
                }
                .into(),
                link: Some(notify::item_link(
                    runtime.local_host_ref.as_str(),
                    &format!("{kind}:{task_id}"),
                )),
            })
            .collect();
        drop(told);
        runtime.runs.tell(items);
    });
}

#[cfg(test)]
mod tests;
