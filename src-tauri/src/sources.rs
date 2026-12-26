//! Sources: read-only access, for an Agent run, to earlier native sessions
//! (`docs/research/continuity-redesign.md`).
//!
//! The user attaches a session to a conversation on this device: one here,
//! or one on a paired device that shares its folder with "Agents may read
//! sessions" on. While a turn of that conversation runs, its Agent can read
//! the attached sessions through five read-only tools (`sources`, `outline`,
//! `read`, `search`, `changes`), as much or as little as it decides. Maris
//! builds no context: it serves the provider's own history, turn by turn,
//! and writes only a short deterministic pointer into the turn that first
//! has a new set of sources.
//!
//! The tools are served by Maris's own executable (`SERVER_ARG <file>`),
//! which the Agent's harness starts as a stdio MCP server. It holds no
//! authority: each call goes to the running Maris over loopback with a
//! token minted for exactly one running task and revoked when it ends.
//! Maris checks the grant on every call, so detaching a source, stopping a
//! share or ending the task stops further reads at once.
//!
//! The same five calls exist for a shell: `"$MARIS" --maris-read outline S1`
//! (`MARIS` and `MARIS_SOURCES` are set on the Agent's process while it has
//! sources), for an Agent or harness without MCP.
//!
//! A conversation may also run on a paired device (a folder it shares with
//! this one, or one this device has Full Access to). Its grant stays here:
//! that device binds the same tools for the turn, and every call comes back
//! here over the Bridge, as `native_agent.session_query` `relay`, where it
//! is checked against this device's own record of the run and its grant.
//!
//! Authority: a grant is data this device's user created by an action, for
//! one conversation they started. It is never execution authority, never
//! widens a share, and nothing a peer sends creates one. A remote source is
//! read only through that device's own share, checked there on every call.
//!
//! Lineage: Continue with… records that a conversation continues a session
//! (`LineageV1`), on this device only; both sessions' views show it.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::host_runtime::HostRuntime;
use crate::native_agent::sessions::{
    self, SourceHistoryV1, SourceTurnV1, PROVIDER_CLAUDE_CODE, PROVIDER_CODEX,
};
use crate::storage::{self, AppPaths};

/// The MCP server's name, as the Agent sees it (`mcp__maris__read`).
pub(crate) const SERVER: &str = "maris";
/// The argument that starts Maris's executable as the tools' server.
pub(crate) const SERVER_ARG: &str = "--maris-sources";
/// The argument that runs one call from a shell (`CLI_ARG <tool> [S1] [name=value…]`).
pub(crate) const CLI_ARG: &str = "--maris-read";
/// Set on an Agent's process while it has sources: Maris's executable, and
/// the file naming this turn's endpoint and token.
pub(crate) const ENV_PROGRAM: &str = "MARIS";
pub(crate) const ENV_CONFIG: &str = "MARIS_SOURCES";
pub(crate) const TOOLS: [&str; 5] = ["sources", "outline", "read", "search", "changes"];

/// Most sources one conversation may read.
pub(crate) const MAX_SOURCES: usize = 8;
/// Most text one tool call answers with.
pub(crate) const MAX_ANSWER_BYTES: usize = 32 * 1024;
const OUTLINE_PAGE: usize = 100;
const OUTLINE_TEXT: usize = 140;
const MAX_HITS: usize = 20;
const SNIPPET: usize = 160;
const MAX_QUERY: usize = 200;
const MAX_TITLE: usize = 120;
/// A history read again after this long.
const CACHE_TTL: Duration = Duration::from_secs(15);
const CACHE_ENTRIES: usize = 6;
/// How long the tools' server waits for Maris to answer one call.
const CALL_TIMEOUT: Duration = Duration::from_secs(90);
/// Most conversations with sources remembered.
const MAX_CONVERSATIONS: usize = 256;
/// Most continuations remembered.
const MAX_LINEAGE: usize = 200;
/// How long a run on another device is remembered for its reads.
const REMOTE_RUN_TTL: Duration = Duration::from_secs(7 * 24 * 3600);

// --- What a conversation may read ------------------------------------------

/// Where an attached session is.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub(crate) enum SourceLocationV1 {
    /// On this device, in `folder`.
    Local { folder: String },
    /// On a paired device, in a folder it shares with this one.
    #[serde(rename_all = "camelCase")]
    Remote {
        room_id: String,
        host_ref: String,
        device_label: String,
        scope_ref: String,
        folder_label: String,
    },
}

/// One session a conversation may read.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SourceV1 {
    /// `S1`, `S2`, …: how the Agent names it.
    pub(crate) id: String,
    pub(crate) provider: String,
    pub(crate) session_id: String,
    pub(crate) title: String,
    pub(crate) location: SourceLocationV1,
    pub(crate) attached_at: i64,
}

/// A session the user chose to attach.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SourceInputV1 {
    pub(crate) provider: String,
    pub(crate) session_id: String,
    #[serde(default)]
    pub(crate) title: String,
    pub(crate) location: SourceLocationV1,
}

/// The sources of one conversation, and which set its last pointer named.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConversationSourcesV1 {
    sources: Vec<SourceV1>,
    /// The digest of the sources the last pointer note carried.
    #[serde(default)]
    noted: String,
    /// Set by the conversation's first turn with sources, then its session.
    #[serde(default)]
    bound: Option<BoundConversationV1>,
}

/// The key of a conversation's grant: the id this device's view made for
/// that one conversation (a new conversation, or a draft about to begin
/// one). Never derived from its Agent, folder or device, so a new
/// conversation in the same place inherits nothing (Source authority).
pub(crate) fn conversation_key(conversation_id: &str) -> AppResult<String> {
    let id = conversation_id.trim();
    if id.is_empty()
        || id.len() > MAX_CONVERSATION_ID
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
    {
        return Err(AppError::InvalidInput(
            "That conversation cannot read sessions.".into(),
        ));
    }
    Ok(format!("{CONVERSATION_PREFIX}{id}"))
}

const CONVERSATION_PREFIX: &str = "conv:";
const MAX_CONVERSATION_ID: usize = 200;

/// Where a conversation runs. Fixed by its first turn with sources: a later
/// turn elsewhere does not get them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub(crate) enum ConversationPlaceV1 {
    /// A folder on this device (canonical path).
    Local { folder: String },
    /// A folder of a paired device: its share reference, or its full path
    /// there (Codex under Full Access).
    #[serde(rename_all = "camelCase")]
    Remote {
        room_id: String,
        host_ref: String,
        workspace: String,
    },
    /// A folder of this device sent to a paired device for the turn
    /// (workspace Movement): the canonical path here.
    #[serde(rename_all = "camelCase")]
    Moved {
        room_id: String,
        host_ref: String,
        folder: String,
    },
}

impl ConversationPlaceV1 {
    fn on(&self, room: &str, host: Option<&str>) -> bool {
        match self {
            Self::Local { .. } => false,
            Self::Remote {
                room_id, host_ref, ..
            }
            | Self::Moved {
                room_id, host_ref, ..
            } => room_id == room && host.is_none_or(|host| host == host_ref),
        }
    }

    /// The paired device it runs on.
    fn host(&self) -> Option<(&str, &str)> {
        match self {
            Self::Local { .. } => None,
            Self::Remote {
                room_id, host_ref, ..
            }
            | Self::Moved {
                room_id, host_ref, ..
            } => Some((room_id, host_ref)),
        }
    }
}

/// What a grant is bound to once its conversation ran: the Agent, the
/// place and, once known, the native session (on that place's device).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BoundConversationV1 {
    provider: String,
    place: ConversationPlaceV1,
    #[serde(default)]
    session_id: Option<String>,
}

fn valid_provider(provider: &str) -> bool {
    provider == PROVIDER_CODEX
        || provider == PROVIDER_CLAUDE_CODE
        || provider == sessions::PROVIDER_DSH
}

fn provider_name(provider: &str) -> &'static str {
    if provider == sessions::PROVIDER_DSH {
        "DeepSeek (DSH)"
    } else if provider == PROVIDER_CODEX {
        "Codex"
    } else {
        "Claude Code"
    }
}

fn plain(text: &str, max: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    sessions::quote(text.trim(), max)
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

// --- The service --------------------------------------------------------------

/// What a token's calls read.
#[derive(Clone, Debug, Eq, PartialEq)]
enum TokenUseV1 {
    /// A turn of a conversation this device's user started here.
    Conversation { key: String, task: Option<String> },
    /// A turn a paired device asked this device to run, with sources it
    /// holds: every call goes back to that device, which checks it.
    Relay {
        room_id: String,
        requester: String,
        task_id: String,
    },
}

/// A turn this device's user started on a paired device, with sources.
#[derive(Clone, Debug)]
struct RemoteRunV1 {
    key: String,
    room_id: String,
    host_ref: String,
    at: Instant,
}

/// That a conversation continues a session: Continue with… records it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LineageV1 {
    pub(crate) id: String,
    pub(crate) at: i64,
    /// The conversation that continues it.
    #[serde(skip)]
    pub(crate) conversation: String,
    /// The continuing Agent.
    pub(crate) provider: String,
    /// Where it runs, as the user chose it: `folder "app" on Windows PC`.
    pub(crate) place: String,
    /// Its native session, once a turn named it.
    #[serde(default)]
    pub(crate) session_id: Option<String>,
    /// The paired device that session is on (Bridge, HostRef); absent for
    /// this device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) session_room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) session_host: Option<String>,
    /// The session it continues, as it was attached.
    pub(crate) source: SourceV1,
}

#[derive(Deserialize, Serialize)]
struct StoredLineageV1 {
    conversation: String,
    #[serde(flatten)]
    lineage: LineageV1,
}

/// A session's lineage on this device.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionLineageV1 {
    /// The sessions it continues (as a conversation started by Continue with…).
    pub(crate) continues: Vec<LineageV1>,
    /// The conversations that continue it.
    pub(crate) continued_in: Vec<LineageV1>,
}

/// Grants, the loopback server and its tokens. One per Host.
#[derive(Default)]
pub(crate) struct SourcesV1 {
    paths: Option<AppPaths>,
    grants: Mutex<HashMap<String, ConversationSourcesV1>>,
    tokens: Mutex<HashMap<String, TokenUseV1>>,
    /// Turns started on paired devices, by task: whose reads come back here.
    remote_runs: Mutex<HashMap<String, RemoteRunV1>>,
    /// Remote turns whose session this device already asked for.
    asked_sessions: Mutex<std::collections::HashSet<String>>,
    lineage: Mutex<Vec<LineageV1>>,
    server: Mutex<Option<u16>>,
    /// The executable that serves the tools, where a test binary cannot.
    #[cfg(test)]
    tools_program: Mutex<Option<PathBuf>>,
}

impl SourcesV1 {
    pub(crate) fn with_paths(paths: AppPaths) -> AppResult<Self> {
        // A grant from before grants were bound to one conversation was
        // keyed by its Agent and folder, so any new conversation there would
        // inherit it: it is dropped, never carried over.
        let mut grants = HashMap::new();
        for (key, json) in storage::load_source_grants(&paths)? {
            match serde_json::from_str::<ConversationSourcesV1>(&json) {
                Ok(sources) if key.starts_with(CONVERSATION_PREFIX) => {
                    grants.insert(key, sources);
                }
                _ => storage::save_source_grant(&paths, &key, None)?,
            }
        }
        let mut lineage: Vec<LineageV1> = storage::load_source_lineage(&paths)?
            .into_iter()
            .filter_map(|json| serde_json::from_str::<StoredLineageV1>(&json).ok())
            .map(|stored| LineageV1 {
                conversation: stored.conversation,
                ..stored.lineage
            })
            .collect();
        lineage.sort_by_key(|entry| entry.at);
        Ok(Self {
            paths: Some(paths),
            grants: Mutex::new(grants),
            lineage: Mutex::new(lineage),
            ..Self::default()
        })
    }

    fn save(&self, key: &str, sources: Option<&ConversationSourcesV1>) -> AppResult<()> {
        if let Some(paths) = &self.paths {
            // A conversation that ran keeps its binding with no sources, so
            // sessions attached later are still only its own.
            let json = sources
                .filter(|sources| !sources.sources.is_empty() || sources.bound.is_some())
                .map(serde_json::to_string)
                .transpose()?;
            storage::save_source_grant(paths, key, json.as_deref())?;
        }
        Ok(())
    }

    /// The sources of a conversation.
    pub(crate) fn list(&self, key: &str) -> Vec<SourceV1> {
        self.grants
            .lock()
            .get(key)
            .map(|sources| sources.sources.clone())
            .unwrap_or_default()
    }

    /// Attaches a session the user chose. A local one must be a session in
    /// a folder this user may name; a remote one is checked by that device
    /// on every read.
    pub(crate) fn attach(
        &self,
        paths: &AppPaths,
        key: &str,
        input: SourceInputV1,
    ) -> AppResult<Vec<SourceV1>> {
        if !valid_provider(&input.provider) {
            return Err(AppError::InvalidInput(
                "Unknown native Agent provider.".into(),
            ));
        }
        if input.session_id.is_empty()
            || input.session_id.len() > 64
            || !input
                .session_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(AppError::InvalidInput(
                "That session cannot be attached.".into(),
            ));
        }
        let location = match input.location {
            SourceLocationV1::Local { folder } => {
                let folder = sessions::authorized_workspaces(paths, std::slice::from_ref(&folder))?
                    .into_iter()
                    .next()
                    .ok_or_else(|| AppError::InvalidInput("That folder cannot be read.".into()))?;
                SourceLocationV1::Local {
                    folder: folder.to_string_lossy().into_owned(),
                }
            }
            SourceLocationV1::Remote {
                room_id,
                host_ref,
                device_label,
                scope_ref,
                folder_label,
            } => {
                if room_id.is_empty()
                    || host_ref.is_empty()
                    || scope_ref.is_empty()
                    || room_id.len() > 128
                    || host_ref.len() > 256
                    || scope_ref.len() > 128
                {
                    return Err(AppError::InvalidInput(
                        "That session cannot be attached.".into(),
                    ));
                }
                SourceLocationV1::Remote {
                    room_id,
                    host_ref,
                    device_label: plain(&device_label, 80),
                    scope_ref,
                    folder_label: plain(&folder_label, 80),
                }
            }
        };
        let mut grants = self.grants.lock();
        // Drafts that never ran leave grants behind: past the bound, the
        // conversation attached to least recently goes, a draft before one
        // that ran.
        let mut evicted = None;
        if !grants.contains_key(key) && grants.len() >= MAX_CONVERSATIONS {
            evicted = grants
                .iter()
                .min_by_key(|(_, entry)| {
                    (
                        entry.bound.is_some(),
                        entry
                            .sources
                            .iter()
                            .map(|source| source.attached_at)
                            .max()
                            .unwrap_or(0),
                    )
                })
                .map(|(key, _)| key.clone());
            if let Some(evicted) = &evicted {
                grants.remove(evicted);
            }
        }
        let entry = grants.entry(key.to_owned()).or_default();
        if entry.sources.iter().any(|source| {
            source.provider == input.provider
                && source.session_id == input.session_id
                && source.location == location
        }) {
            return Ok(entry.sources.clone());
        }
        if entry.sources.len() >= MAX_SOURCES {
            return Err(AppError::InvalidInput(format!(
                "A conversation reads at most {MAX_SOURCES} sessions."
            )));
        }
        let number = (1..)
            .find(|n| {
                !entry
                    .sources
                    .iter()
                    .any(|source| source.id == format!("S{n}"))
            })
            .unwrap_or(1);
        entry.sources.push(SourceV1 {
            id: format!("S{number}"),
            provider: input.provider,
            session_id: input.session_id,
            title: plain(&input.title, MAX_TITLE),
            location,
            attached_at: now(),
        });
        let sources = entry.clone();
        drop(grants);
        if let Some(evicted) = evicted {
            self.save(&evicted, None)?;
        }
        self.save(key, Some(&sources))?;
        Ok(sources.sources)
    }

    /// Removes one source, or (`id` absent) all of them. Reads stop at once.
    pub(crate) fn detach(&self, key: &str, id: Option<&str>) -> AppResult<Vec<SourceV1>> {
        let mut grants = self.grants.lock();
        let remaining = match grants.get_mut(key) {
            Some(entry) => {
                entry
                    .sources
                    .retain(|source| id.is_some_and(|id| source.id != id));
                entry.clone()
            }
            None => ConversationSourcesV1::default(),
        };
        if remaining.sources.is_empty() && remaining.bound.is_none() {
            grants.remove(key);
        }
        drop(grants);
        self.save(key, Some(&remaining))?;
        Ok(remaining.sources)
    }

    /// Detaches every source on a Bridge (or on one of its peers) that ended
    /// or was forgotten, and forgets conversations there and continuations
    /// of sessions there.
    pub(crate) fn forget_remote(&self, room: &str, host: Option<&str>) -> AppResult<()> {
        let on_it = |source: &SourceV1| match &source.location {
            SourceLocationV1::Remote {
                room_id, host_ref, ..
            } => room_id == room && host.is_none_or(|host| host == host_ref),
            SourceLocationV1::Local { .. } => false,
        };
        let bound_there: Vec<String> = self
            .grants
            .lock()
            .iter()
            .filter(|(_, entry)| {
                entry
                    .bound
                    .as_ref()
                    .is_some_and(|bound| bound.place.on(room, host))
            })
            .map(|(key, _)| key.clone())
            .collect();
        let changed: Vec<(String, ConversationSourcesV1)> = {
            let mut grants = self.grants.lock();
            let mut changed = Vec::new();
            for (key, entry) in grants.iter_mut() {
                let before = entry.sources.len();
                if bound_there.contains(key) {
                    // The conversation is gone with its device.
                    entry.sources.clear();
                    entry.bound = None;
                    changed.push((key.clone(), entry.clone()));
                    continue;
                }
                entry.sources.retain(|source| !on_it(source));
                if entry.sources.len() != before {
                    changed.push((key.clone(), entry.clone()));
                }
            }
            grants.retain(|_, entry| !entry.sources.is_empty() || entry.bound.is_some());
            changed
        };
        for (key, entry) in changed {
            self.save(&key, Some(&entry))?;
        }
        self.remote_runs.lock().retain(|_, run| {
            !(run.room_id == room && host.is_none_or(|host| host == run.host_ref))
        });
        let gone: Vec<String> = self
            .lineage
            .lock()
            .iter()
            .filter(|entry| {
                on_it(&entry.source)
                    || bound_there.contains(&entry.conversation)
                    || entry.session_room.as_deref() == Some(room)
                        && host.is_none_or(|host| entry.session_host.as_deref() == Some(host))
            })
            .map(|entry| entry.id.clone())
            .collect();
        if !gone.is_empty() {
            self.lineage
                .lock()
                .retain(|entry| !gone.contains(&entry.id));
            if let Some(paths) = &self.paths {
                for id in &gone {
                    storage::save_source_lineage(paths, id, None)?;
                }
            }
        }
        Ok(())
    }

    /// The pointer note for a turn of `key`, when its set of sources is new
    /// to the conversation (or the turn begins a new one), and the digest
    /// that marks the set as given.
    fn note_for(
        &self,
        runtime: &Arc<HostRuntime>,
        key: &str,
        sources: &[SourceV1],
        new_conversation: bool,
        view: &NoteViewV1,
    ) -> AppResult<(Option<String>, String)> {
        let digest = hex::encode(sha2_digest(serde_json::to_string(sources)?.as_bytes()));
        let noted = self
            .grants
            .lock()
            .get(key)
            .map(|entry| entry.noted.clone())
            .unwrap_or_default();
        if !new_conversation && noted == digest {
            return Ok((None, digest));
        }
        let facts = local_facts(runtime, sources);
        Ok((Some(pointer_note(sources, &facts, view)), digest))
    }

    fn mark_noted(&self, key: &str, digest: &str) {
        let mut grants = self.grants.lock();
        if let Some(entry) = grants.get_mut(key) {
            entry.noted = digest.to_owned();
            let saved = entry.clone();
            drop(grants);
            let _ = self.save(key, Some(&saved));
        }
    }

    /// Writes the tools' configuration (the loopback address and `token`)
    /// for one binding, named by `name`.
    fn bind(
        &self,
        runtime: &Arc<HostRuntime>,
        name: &str,
        token: &str,
    ) -> AppResult<SourceToolsV1> {
        let paths = self
            .paths
            .as_ref()
            .ok_or_else(|| AppError::InvalidInput("Sources are unavailable.".into()))?;
        let port = self.ensure_server(runtime)?;
        let folder = paths.app_data_dir.join("source-tools");
        std::fs::create_dir_all(&folder)?;
        let name = hex::encode(&sha2_digest(name.as_bytes())[..12]);
        let config = folder.join(format!("{name}.json"));
        write_private(
            &config,
            &json!({"url": format!("http://127.0.0.1:{port}/call"), "token": token}).to_string(),
        )?;
        #[cfg(test)]
        let program = match self.tools_program.lock().clone() {
            Some(program) => program,
            None => std::env::current_exe()?,
        };
        #[cfg(not(test))]
        let program = std::env::current_exe()?;
        let tools = SourceToolsV1 {
            program,
            config,
            claude_config: folder.join(format!("{name}.mcp.json")),
        };
        write_private(&tools.claude_config, &tools.claude_config_json())?;
        Ok(tools)
    }

    /// For a turn about to start in `key` on this device: the tools'
    /// binding, and the pointer note when its set of sources is new to the
    /// conversation (or the turn begins a new one). Nothing when it has no
    /// sources.
    pub(crate) fn prepare_turn(
        &self,
        runtime: &Arc<HostRuntime>,
        key: &str,
        provider: &str,
        place: &ConversationPlaceV1,
        new_conversation: bool,
    ) -> AppResult<Option<PreparedSourcesV1>> {
        let sources = self.list(key);
        if sources.is_empty() {
            return Ok(None);
        }
        self.bind_turn(key, provider, place, new_conversation)?;
        let token = hex::encode(rand::random::<[u8; 32]>());
        let tools = self.bind(runtime, key, &token)?;
        self.tokens.lock().insert(
            token.clone(),
            TokenUseV1::Conversation {
                key: key.to_owned(),
                task: None,
            },
        );
        let view = NoteViewV1 {
            provider,
            ..Default::default()
        };
        let (note, digest) = self.note_for(runtime, key, &sources, new_conversation, &view)?;
        Ok(Some(PreparedSourcesV1 {
            tools,
            token,
            note,
            digest,
            key: key.to_owned(),
        }))
    }

    /// The turn started as `task_id`: its token lives until that task ends,
    /// and its pointer note counts as given.
    pub(crate) fn started(&self, prepared: &PreparedSourcesV1, task_id: &str) {
        if let Some(TokenUseV1::Conversation { task, .. }) =
            self.tokens.lock().get_mut(&prepared.token)
        {
            *task = Some(task_id.to_owned());
        }
        if prepared.note.is_some() {
            self.mark_noted(&prepared.key, &prepared.digest);
        }
    }

    /// The turn did not start: its token goes.
    pub(crate) fn not_started(&self, prepared: &PreparedSourcesV1) {
        self.tokens.lock().remove(&prepared.token);
    }

    /// A task ended: tokens minted for it stop working.
    pub(crate) fn task_ended(&self, task_id: &str) {
        self.tokens.lock().retain(|_, used| match used {
            TokenUseV1::Conversation { task, .. } => task.as_deref() != Some(task_id),
            TokenUseV1::Relay { task_id: task, .. } => task != task_id,
        });
    }

    /// For a turn this device's user is about to start in `key`, a
    /// conversation on the paired device `host_ref`: the pointer note when
    /// due, as that device's Agent reads it. Nothing when it has no sources.
    pub(crate) fn prepare_remote_turn(
        &self,
        runtime: &Arc<HostRuntime>,
        key: &str,
        provider: &str,
        place: &ConversationPlaceV1,
        new_conversation: bool,
    ) -> AppResult<Option<RemoteTurnSourcesV1>> {
        let sources = self.list(key);
        if sources.is_empty() {
            return Ok(None);
        }
        let host_ref = place
            .host()
            .map(|(_, host)| host.to_owned())
            .ok_or_else(|| {
                AppError::InvalidInput("That conversation is not on a paired device.".into())
            })?;
        let host_ref = host_ref.as_str();
        self.bind_turn(key, provider, place, new_conversation)?;
        let this_device = crate::device_profile::device_name();
        let view = NoteViewV1 {
            provider,
            reader_host_ref: Some(host_ref),
            this_device: &this_device,
        };
        let (note, digest) = self.note_for(runtime, key, &sources, new_conversation, &view)?;
        Ok(Some(RemoteTurnSourcesV1 {
            key: key.to_owned(),
            note,
            digest,
        }))
    }

    /// A turn of conversation `key` was sent to `host_ref` as `task_id`:
    /// reads that device sends back for it are answered from `key`'s grant
    /// while the task runs, and the session it reports is the
    /// conversation's. `prepared`: what the turn carried from the grant.
    pub(crate) fn remote_started(
        &self,
        key: &str,
        prepared: Option<&RemoteTurnSourcesV1>,
        task_id: &str,
        room_id: &str,
        host_ref: &str,
    ) {
        let mut runs = self.remote_runs.lock();
        runs.retain(|_, run| run.at.elapsed() < REMOTE_RUN_TTL);
        runs.insert(
            task_id.to_owned(),
            RemoteRunV1 {
                key: key.to_owned(),
                room_id: room_id.to_owned(),
                host_ref: host_ref.to_owned(),
                at: Instant::now(),
            },
        );
        drop(runs);
        if let Some(prepared) = prepared.filter(|prepared| prepared.note.is_some()) {
            self.mark_noted(&prepared.key, &prepared.digest);
        }
    }

    /// The device that ran `task_id` (a turn sent from here) reported its
    /// native session: the conversation's grant and lineage are bound to it.
    pub(crate) fn remote_session(
        &self,
        task_id: &str,
        room_id: &str,
        host_ref: &str,
        session_id: &str,
    ) {
        if let Some(key) = self.remote_run(task_id, room_id, host_ref) {
            self.name_session(&key, session_id, Some((room_id, host_ref)));
        }
    }

    /// Whether to ask the device that runs `task_id` which session it is:
    /// a turn of a conversation started from here, asked for at most once.
    pub(crate) fn should_ask_session(&self, task_id: &str) -> bool {
        if !self.remote_runs.lock().contains_key(task_id) {
            return false;
        }
        let mut asked = self.asked_sessions.lock();
        if asked.len() >= 1024 {
            asked.clear();
        }
        asked.insert(task_id.to_owned())
    }

    /// Fixes where a conversation with sources runs, at its first turn with
    /// them, and refuses a turn anywhere else, with another Agent, or a new
    /// conversation reusing a grant already bound to a session.
    fn bind_turn(
        &self,
        key: &str,
        provider: &str,
        place: &ConversationPlaceV1,
        new_conversation: bool,
    ) -> AppResult<()> {
        if !valid_provider(provider) {
            return Err(AppError::InvalidInput(
                "Unknown native Agent provider.".into(),
            ));
        }
        let saved = {
            let mut grants = self.grants.lock();
            let Some(entry) = grants.get_mut(key) else {
                return Ok(());
            };
            match &entry.bound {
                None => {
                    entry.bound = Some(BoundConversationV1 { provider: provider.to_owned(), place: place.clone(), session_id: None });
                    Some(entry.clone())
                }
                Some(bound) if bound.provider == provider && &bound.place == place => {
                    if new_conversation && bound.session_id.is_some() {
                        return Err(AppError::InvalidInput(
                            "These sessions belong to an earlier conversation. Start the new conversation from its own view to attach sessions to it.".into(),
                        ));
                    }
                    None
                }
                Some(_) => {
                    return Err(AppError::InvalidInput(
                        "These sessions were attached for this conversation with another Agent or in another place, so nothing was sent. Detach them, or continue the conversation where it began.".into(),
                    ))
                }
            }
        };
        if let Some(saved) = saved {
            self.save(key, Some(&saved))?;
        }
        Ok(())
    }

    /// Whether `session_id` (on `host`, or this device) is the session the
    /// conversation's grant is bound to, or it is bound to none yet.
    pub(crate) fn session_matches(&self, key: &str, session_id: &str, host: Option<&str>) -> bool {
        self.grants
            .lock()
            .get(key)
            .and_then(|entry| entry.bound.as_ref())
            .is_none_or(|bound| {
                bound
                    .session_id
                    .as_deref()
                    .is_none_or(|bound_id| bound_id == session_id)
                    && bound.place.host().map(|(_, bound_host)| bound_host) == host
            })
    }

    /// On the device asked to run a turn with sources: the tools' binding
    /// for exactly `task_id`, whose calls go back to `requester`.
    pub(crate) fn prepare_relay(
        &self,
        runtime: &Arc<HostRuntime>,
        room_id: &str,
        requester: &str,
        task_id: &str,
    ) -> AppResult<SourceToolsV1> {
        let wanted = TokenUseV1::Relay {
            room_id: room_id.to_owned(),
            requester: requester.to_owned(),
            task_id: task_id.to_owned(),
        };
        let existing = self
            .tokens
            .lock()
            .iter()
            .find(|(_, used)| **used == wanted)
            .map(|(token, _)| token.clone());
        let token = existing.unwrap_or_else(|| hex::encode(rand::random::<[u8; 32]>()));
        let tools = self.bind(runtime, &format!("relay:{task_id}"), &token)?;
        self.tokens.lock().insert(token, wanted);
        Ok(tools)
    }

    /// The conversation whose grant a relayed read of `task_id` uses, if
    /// `host_ref` on `room_id` is the device that task was sent to.
    fn remote_run(&self, task_id: &str, room_id: &str, host_ref: &str) -> Option<String> {
        self.remote_runs
            .lock()
            .get(task_id)
            .filter(|run| run.room_id == room_id && run.host_ref == host_ref)
            .map(|run| run.key.clone())
    }

    // --- Lineage ------------------------------------------------------------

    /// Continue with…: attaches `input` to `key` and records that the
    /// conversation continues it.
    pub(crate) fn continue_with(
        &self,
        paths: &AppPaths,
        key: &str,
        input: SourceInputV1,
        provider: &str,
        place: &str,
    ) -> AppResult<Vec<SourceV1>> {
        if self
            .grants
            .lock()
            .get(key)
            .is_some_and(|entry| entry.bound.is_some())
        {
            return Err(AppError::InvalidInput(
                "Continue with… begins a new conversation.".into(),
            ));
        }
        if !valid_provider(provider) {
            return Err(AppError::InvalidInput(
                "Unknown native Agent provider.".into(),
            ));
        }
        let (session_provider, session_id) = (input.provider.clone(), input.session_id.clone());
        let sources = self.attach(paths, key, input)?;
        let source = sources
            .iter()
            .find(|source| source.provider == session_provider && source.session_id == session_id)
            .cloned()
            .ok_or_else(|| AppError::InvalidInput("That session cannot be attached.".into()))?;
        let entry = LineageV1 {
            id: uuid::Uuid::new_v4().to_string(),
            at: now(),
            conversation: key.to_owned(),
            provider: provider.to_owned(),
            place: plain(place, 160),
            session_id: None,
            session_room: None,
            session_host: None,
            source,
        };
        let removed = {
            let mut lineage = self.lineage.lock();
            lineage.push(entry.clone());
            let excess = lineage.len().saturating_sub(MAX_LINEAGE);
            lineage
                .drain(..excess)
                .map(|old| old.id)
                .collect::<Vec<_>>()
        };
        if let Some(paths) = &self.paths {
            let stored = StoredLineageV1 {
                conversation: entry.conversation.clone(),
                lineage: entry.clone(),
            };
            storage::save_source_lineage(paths, &entry.id, Some(&serde_json::to_string(&stored)?))?;
            for id in removed {
                storage::save_source_lineage(paths, &id, None)?;
            }
        }
        Ok(sources)
    }

    /// A turn of `key` ran in `session_id`, on this device or (`on`:
    /// Bridge, HostRef) a paired one: the conversation's grant is bound to
    /// that session, and the latest continuation recorded for it that names
    /// no session yet is that session's.
    pub(crate) fn name_session(&self, key: &str, session_id: &str, on: Option<(&str, &str)>) {
        let bound = {
            let mut grants = self.grants.lock();
            grants.get_mut(key).and_then(|entry| {
                let bound = entry.bound.as_mut()?;
                if bound.session_id.is_some() || bound.place.host() != on {
                    return None;
                }
                bound.session_id = Some(session_id.to_owned());
                Some(entry.clone())
            })
        };
        if let Some(bound) = bound {
            let _ = self.save(key, Some(&bound));
        }
        let named = {
            let mut lineage = self.lineage.lock();
            let Some(entry) = lineage
                .iter_mut()
                .rev()
                .find(|entry| entry.conversation == key)
            else {
                return;
            };
            if entry.session_id.is_some() {
                return;
            }
            entry.session_id = Some(session_id.to_owned());
            entry.session_room = on.map(|(room, _)| room.to_owned());
            entry.session_host = on.map(|(_, host)| host.to_owned());
            entry.clone()
        };
        if let Some(paths) = &self.paths {
            let stored = StoredLineageV1 {
                conversation: named.conversation.clone(),
                lineage: named.clone(),
            };
            if let Ok(json) = serde_json::to_string(&stored) {
                let _ = storage::save_source_lineage(paths, &named.id, Some(&json));
            }
        }
    }

    /// What this device recorded about `session_id` of `provider`, a
    /// session on this device or (`host`) on that paired device.
    /// The Sources of the conversations here whose turns ran in this
    /// session on this device, by conversation id (as the desk named it).
    pub(crate) fn session_sources(
        &self,
        provider: &str,
        session_id: &str,
    ) -> Vec<(String, Vec<SourceV1>)> {
        let mut found: Vec<(String, Vec<SourceV1>)> = self
            .grants
            .lock()
            .iter()
            .filter(|(_, grant)| {
                grant.bound.as_ref().is_some_and(|bound| {
                    bound.provider == provider
                        && bound.session_id.as_deref() == Some(session_id)
                        && matches!(bound.place, ConversationPlaceV1::Local { .. })
                })
            })
            .map(|(key, grant)| {
                (
                    key.trim_start_matches(CONVERSATION_PREFIX).to_owned(),
                    grant.sources.clone(),
                )
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    }

    pub(crate) fn session_lineage(
        &self,
        provider: &str,
        session_id: &str,
        host: Option<&str>,
    ) -> SessionLineageV1 {
        let lineage = self.lineage.lock();
        let source_host = |source: &SourceV1| match &source.location {
            SourceLocationV1::Local { .. } => None,
            SourceLocationV1::Remote { host_ref, .. } => Some(host_ref.clone()),
        };
        SessionLineageV1 {
            continues: lineage
                .iter()
                .filter(|entry| {
                    entry.provider == provider
                        && entry.session_id.as_deref() == Some(session_id)
                        && entry.session_host.as_deref() == host
                })
                .cloned()
                .collect(),
            continued_in: lineage
                .iter()
                .filter(|entry| {
                    entry.source.provider == provider
                        && entry.source.session_id == session_id
                        && source_host(&entry.source).as_deref() == host
                })
                .cloned()
                .collect(),
        }
    }

    /// The latest continuation recorded for a conversation.
    pub(crate) fn conversation_lineage(&self, key: &str) -> Option<LineageV1> {
        self.lineage
            .lock()
            .iter()
            .rev()
            .find(|entry| entry.conversation == key)
            .cloned()
    }

    fn ensure_server(&self, runtime: &Arc<HostRuntime>) -> AppResult<u16> {
        let mut server = self.server.lock();
        if let Some(port) = *server {
            return Ok(port);
        }
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let state = runtime.clone();
        runtime.spawn(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                return;
            };
            let router = axum::Router::new()
                .route("/call", axum::routing::post(call))
                .with_state(state);
            let _ = axum::serve(listener, router).await;
        });
        *server = Some(port);
        Ok(port)
    }

    /// The tasks whose reads go back to another device, on this one.
    #[cfg(test)]
    pub(crate) fn relayed_tasks_for_test(&self) -> Vec<String> {
        self.tokens
            .lock()
            .values()
            .filter_map(|used| match used {
                TokenUseV1::Relay { task_id, .. } => Some(task_id.clone()),
                TokenUseV1::Conversation { .. } => None,
            })
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn set_tools_program_for_test(&self, program: PathBuf) {
        *self.tools_program.lock() = Some(program);
    }

    fn token_use(&self, token: &str) -> Option<TokenUseV1> {
        self.tokens.lock().get(token).cloned()
    }
}

/// What a turn on a paired device carries from here: the note, when due.
pub(crate) struct RemoteTurnSourcesV1 {
    key: String,
    pub(crate) note: Option<String>,
    digest: String,
}

/// What a turn with sources carries.
pub(crate) struct PreparedSourcesV1 {
    pub(crate) tools: SourceToolsV1,
    token: String,
    /// The pointer note, when this set of sources is new to the conversation.
    pub(crate) note: Option<String>,
    digest: String,
    key: String,
}

fn sha2_digest(bytes: &[u8]) -> Vec<u8> {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).to_vec()
}

fn write_private(path: &Path, content: &str) -> AppResult<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(content.as_bytes())?;
    Ok(())
}

/// Whose Agent reads a pointer note.
#[derive(Default)]
pub(crate) struct NoteViewV1<'a> {
    pub(crate) provider: &'a str,
    /// The paired device that runs the turn; absent for this device.
    pub(crate) reader_host_ref: Option<&'a str>,
    /// This device's name, for a reader elsewhere.
    pub(crate) this_device: &'a str,
}

/// Maris's facts about this device's sources, by source id: turns, the last
/// turn's outcome, and whether something holds the session open.
fn local_facts(runtime: &Arc<HostRuntime>, sources: &[SourceV1]) -> HashMap<String, String> {
    let local: Vec<&SourceV1> = sources
        .iter()
        .filter(|source| matches!(source.location, SourceLocationV1::Local { .. }))
        .collect();
    if local.is_empty() {
        return HashMap::new();
    }
    let (claude, codex) = runtime.native_agents.lock().session_sources();
    local
        .into_iter()
        .filter_map(|source| {
            let SourceLocationV1::Local { folder } = &source.location else {
                return None;
            };
            let snapshot = sessions::inspect(
                &claude,
                &codex,
                &[PathBuf::from(folder)],
                &source.provider,
                &source.session_id,
            )
            .ok()?;
            Some((source.id.clone(), facts_line(&snapshot)))
        })
        .collect()
}

fn facts_line(snapshot: &sessions::NativeSessionSnapshotV1) -> String {
    let outcome = serde_json::to_value(snapshot.session.last_turn.outcome)
        .ok()
        .and_then(|value| value.as_str().map(|outcome| outcome.replace('_', " ")))
        .unwrap_or_else(|| "unknown".into());
    format!(
        "{} prompt(s){}, last turn {} ({outcome}), {}",
        snapshot.activity.user_turns,
        if snapshot.history_complete {
            ""
        } else {
            " or more"
        },
        date(snapshot.session.last_activity_at_ms),
        live_line(&snapshot.session.live.state),
    )
}

/// The note a turn carries when its conversation's sources are new to it:
/// what it may read and how. Facts only; never a summary.
pub(crate) fn pointer_note(
    sources: &[SourceV1],
    facts: &HashMap<String, String>,
    view: &NoteViewV1,
) -> String {
    let Some(first) = sources.first() else {
        return String::new();
    };
    let example = &first.id;
    let mut note = format!(
        "[Maris] Earlier sessions (read-only). Optional MCP calls include \
         mcp__maris__outline({{\"source\":\"{example}\"}}) and mcp__maris__read({{\"source\":\"{example}\",\"turn\":1}}). \
         Also available: sources (status), search, changes.\n",
    );
    if view.provider == PROVIDER_CODEX {
        note.push_str(
            "If using functions.exec, you can check ALL_TOOLS and call the chosen tools.mcp__maris__* \
             in the same invocation.\n",
        );
    }
    let folder_of = |folder: &str| {
        Path::new(folder).file_name().map_or_else(
            || folder.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    for source in sources {
        let place = match (&source.location, view.reader_host_ref) {
            (SourceLocationV1::Local { folder }, None) => {
                format!("folder \"{}\" on this device", folder_of(folder))
            }
            (SourceLocationV1::Local { folder }, Some(_)) => format!(
                "folder \"{}\" on {}",
                folder_of(folder),
                plain(view.this_device, 80)
            ),
            (
                SourceLocationV1::Remote {
                    host_ref,
                    folder_label,
                    ..
                },
                Some(reader),
            ) if reader == host_ref => {
                format!("folder \"{folder_label}\" on this device")
            }
            (
                SourceLocationV1::Remote {
                    device_label,
                    folder_label,
                    ..
                },
                _,
            ) => format!("folder \"{folder_label}\" on {device_label}"),
        };
        let title = if source.title.is_empty() {
            String::new()
        } else {
            format!(" \"{}\"", source.title)
        };
        let facts = facts
            .get(&source.id)
            .map(|facts| format!(" {facts}."))
            .unwrap_or_default();
        note.push_str(&format!(
            "- {}: {} session{title}, {place}.{facts}\n",
            source.id,
            provider_name(&source.provider)
        ));
    }
    note.push_str(&format!(
        "Read only what you need. Agent replies are not verified facts. \
         Shell fallback: \
         \"${ENV_PROGRAM}\" {CLI_ARG} outline {example} (PowerShell: & $env:{ENV_PROGRAM} {CLI_ARG} outline {example}).\n\n"
    ));
    note
}

// --- The tools ----------------------------------------------------------------

/// The binding of the tools for one conversation's turns: Maris's own
/// executable as a stdio MCP server, reading `config` (the loopback address
/// and this turn's token, rewritten before each turn).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SourceToolsV1 {
    pub(crate) program: PathBuf,
    pub(crate) config: PathBuf,
    /// The same server, as Claude Code's `--mcp-config` file.
    pub(crate) claude_config: PathBuf,
}

impl SourceToolsV1 {
    pub(crate) fn server_args(&self) -> Vec<String> {
        vec![
            SERVER_ARG.to_owned(),
            self.config.to_string_lossy().into_owned(),
        ]
    }

    /// The environment an Agent's process gets with these tools, for the
    /// shell form of the same calls (`CLI_ARG`).
    pub(crate) fn env(&self) -> [(&'static str, std::ffi::OsString); 2] {
        [
            (ENV_PROGRAM, self.program.clone().into_os_string()),
            (ENV_CONFIG, self.config.clone().into_os_string()),
        ]
    }

    pub(crate) fn claude_config_json(&self) -> String {
        json!({"mcpServers": {SERVER: {"type": "stdio", "command": self.program.to_string_lossy(), "args": self.server_args()}}})
            .to_string()
    }

    /// Claude Code's `--allowedTools`: the five tools only. `-p` denies a
    /// tool call that would prompt, so without this none would run.
    pub(crate) fn claude_allowed_tools() -> String {
        TOOLS
            .iter()
            .map(|tool| format!("mcp__{SERVER}__{tool}"))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Codex `app-server -c` overrides: this process only, with `approve`,
    /// so a call runs without a client request (Maris answers none).
    pub(crate) fn codex_overrides(&self) -> Vec<String> {
        let quoted = |text: &str| serde_json::to_string(text).unwrap_or_default();
        vec![
            format!(
                "mcp_servers.{SERVER}.command={}",
                quoted(&self.program.to_string_lossy())
            ),
            format!(
                "mcp_servers.{SERVER}.args=[{}]",
                self.server_args()
                    .iter()
                    .map(|arg| quoted(arg))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            format!("mcp_servers.{SERVER}.default_tools_approval_mode=\"approve\""),
        ]
    }
}

/// What a tool call names.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolArgsV1 {
    #[serde(default)]
    pub(crate) source: Option<String>,
    #[serde(default)]
    pub(crate) turn: Option<usize>,
    #[serde(default)]
    pub(crate) from: Option<usize>,
    #[serde(default)]
    pub(crate) part: Option<String>,
    #[serde(default)]
    pub(crate) offset: Option<usize>,
    #[serde(default)]
    pub(crate) query: Option<String>,
}

fn cut_at(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

// A bounded verbatim prefix, flattened to keep one line per turn. Mark
// omissions even when the first line alone would fit.
fn preview(text: &str, max: usize) -> String {
    let prefix: String = text.trim_start().chars().take(max + 1).collect();
    let mut result = plain(&prefix, max);
    if prefix.chars().count() > max && !result.ends_with('…') {
        result.push('…');
    }
    result
}

// Keep verbatim excerpts around bulky numeric tables/logs. Compare the
// non-numeric fragments, including separators, without parsing their meaning.
fn prompt_preview(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().nth(max).is_none() {
        return plain(text, max);
    }
    let mut compact = String::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let checkpoint = lines.clone();
        let mut repeats = 0;
        // Fold only long runs with at least three numeric fields, so a pair
        // of corrections or a numbered list doesn't disappear.
        if numeric_shape(line).filter(|b| *b == b'0').nth(2).is_some() {
            while lines
                .next_if(|other| numeric_shape(line).eq(numeric_shape(other)))
                .is_some()
            {
                repeats += 1;
            }
        }
        compact.push_str(line);
        if repeats >= 7 {
            compact.push_str(&format!(" [… {repeats} rows omitted]"));
        } else {
            lines = checkpoint;
        }
        compact.push(' ');
    }
    let text = compact.trim();
    let len = text.chars().count();
    if len <= max {
        return plain(text, max);
    }
    // Use the same character budget even when no rows could be folded.
    let width = max / 4;
    debug_assert!(max >= OUTLINE_TEXT);
    let part = |start, size| text.chars().skip(start).take(size).collect::<String>();
    let excerpts = format!(
        "{} […] {} […] {}",
        part(0, max - 2 * width - 10),
        part((len - width) / 2, width),
        part(len - width, width)
    );
    plain(&excerpts, max)
}

fn numeric_shape(line: &str) -> impl Iterator<Item = u8> + '_ {
    let mut digit = false;
    line.bytes().filter_map(move |b| {
        let previous = digit;
        digit = b.is_ascii_digit();
        if digit {
            (!previous).then_some(b'0')
        } else {
            Some(b)
        }
    })
}

fn date(at_ms: Option<u64>) -> String {
    at_ms
        .and_then(|ms| time::OffsetDateTime::from_unix_timestamp((ms / 1000) as i64).ok())
        .map(|at| {
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02} UTC",
                at.year(),
                u8::from(at.month()),
                at.day(),
                at.hour(),
                at.minute()
            )
        })
        .unwrap_or_else(|| "time unknown".into())
}

const NO_CHANGES: &str = "File attribution unavailable for DSH sessions.";

fn turn_part(turn: &SourceTurnV1, part: &str, unavailable: bool) -> Result<String, String> {
    Ok(match part {
        "prompt" => turn.prompt.clone(),
        "reply" => turn.reply.clone(),
        "tools" => turn.tools.join("\n"),
        "changes" if unavailable => return Err(NO_CHANGES.into()),
        "changes" => turn.changed.join("\n"),
        "all" => format!(
            "## Prompt (the user)\n{}\n\n## Reply (the Agent's own account)\n{}\n\n## Tool calls\n{}\n\n## Files its edits named\n{}",
            turn.prompt,
            turn.reply,
            turn.tools.join("\n"),
            if unavailable { NO_CHANGES.to_owned() } else { turn.changed.join("\n") }
        ),
        _ => return Err("`part` is one of prompt, reply, tools, changes or all.".into()),
    })
}

/// Answers `outline`, `read`, `search` or `changes` over one history. Used
/// for local sources here and for remote ones by the device that has them.
pub(crate) fn run_tool(
    history: &SourceHistoryV1,
    tool: &str,
    args: &ToolArgsV1,
) -> Result<String, String> {
    let count = history.turns.len();
    let turn_at = |turn: Option<usize>| -> Result<&SourceTurnV1, String> {
        let turn = turn.ok_or("Name a `turn` (1 is the oldest; see `outline`).")?;
        history
            .turns
            .get(turn.wrapping_sub(1))
            .ok_or_else(|| format!("There is no turn {turn}; the session has {count}."))
    };
    let missing = if history.complete {
        ""
    } else {
        " (older turns are not available: the history is larger than Maris reads)"
    };
    match tool {
        "outline" => {
            let from = args.from.unwrap_or(1).max(1);
            let mut out = format!(
                "{count} turn(s){missing}. Turn, time, prompt → reply, tool calls, files edited:\n"
            );
            // Give short pages space for multi-line corrections, keeping long
            // histories compact. Reserve room for a continuation on UTF-8 pages.
            let rows = count.saturating_sub(from - 1).clamp(1, OUTLINE_PAGE);
            let prompt_limit = (4096 / rows).clamp(OUTLINE_TEXT, 768);
            let mut next = from;
            for (index, turn) in history
                .turns
                .iter()
                .enumerate()
                .skip(from - 1)
                .take(OUTLINE_PAGE)
            {
                let row = format!(
                    "{}. {} · \"{}\" → \"{}\" · {} tool call(s) · {} file(s)\n",
                    index + 1,
                    date(turn.at_ms),
                    prompt_preview(&turn.prompt, prompt_limit),
                    preview(&turn.reply, OUTLINE_TEXT),
                    turn.tools.len(),
                    if history.changes_unavailable {
                        "unavailable".into()
                    } else {
                        turn.changed.len().to_string()
                    }
                );
                if out.len() + row.len() > MAX_ANSWER_BYTES - 80 {
                    break;
                }
                out.push_str(&row);
                next += 1;
            }
            if next <= count {
                out.push_str(&format!("More: outline with from={next}.\n"));
            }
            Ok(out)
        }
        "read" => {
            let turn = turn_at(args.turn)?;
            let text = turn_part(
                turn,
                args.part.as_deref().unwrap_or("all"),
                history.changes_unavailable,
            )?;
            let offset = args.offset.unwrap_or(0).min(text.len());
            let mut start = offset;
            while !text.is_char_boundary(start) {
                start -= 1;
            }
            let page = cut_at(&text[start..], MAX_ANSWER_BYTES - 200);
            let end = start + page.len();
            let mut out = page.to_owned();
            if end < text.len() {
                out.push_str(&format!(
                    "\n\n[{} of {} bytes; more with offset={end}]",
                    end - start,
                    text.len()
                ));
            }
            Ok(out)
        }
        "search" => {
            let query = args
                .query
                .as_deref()
                .map(str::trim)
                .filter(|query| !query.is_empty() && query.len() <= MAX_QUERY)
                .ok_or("Give a `query` (at most 200 characters).")?;
            let needle = query.to_lowercase();
            let mut hits = Vec::new();
            'turns: for (index, turn) in history.turns.iter().enumerate() {
                for (part, text) in [
                    ("prompt", turn.prompt.clone()),
                    ("reply", turn.reply.clone()),
                    ("tools", turn.tools.join("\n")),
                    ("changes", turn.changed.join("\n")),
                ] {
                    let lower = text.to_lowercase();
                    if let Some(at) = lower.find(&needle) {
                        // 'at' indexes lowercase bytes. A multi-byte character or
                        // expanding lowercase mapping can move the original boundary.
                        let mut folded = 0;
                        let matched = text
                            .chars()
                            .take_while(|c| {
                                folded += c.to_lowercase().map(char::len_utf8).sum::<usize>();
                                folded <= at
                            })
                            .count();
                        let begin = matched.saturating_sub(SNIPPET / 2);
                        let snippet: String = text.chars().skip(begin).take(SNIPPET).collect();
                        hits.push(format!(
                            "turn {}, {part}: …{}…",
                            index + 1,
                            plain(&snippet, SNIPPET)
                        ));
                        if hits.len() == MAX_HITS {
                            break 'turns;
                        }
                    }
                }
            }
            Ok(if hits.is_empty() {
                format!("No turn mentions \"{query}\"{missing}.")
            } else {
                format!(
                    "{} match(es){}:\n{}",
                    hits.len(),
                    if hits.len() == MAX_HITS {
                        " (the first 20)"
                    } else {
                        ""
                    },
                    hits.join("\n")
                )
            })
        }
        "changes" if history.changes_unavailable => Err(NO_CHANGES.into()),
        "changes" => {
            let mut out = String::new();
            let turns: Vec<(usize, &SourceTurnV1)> = match args.turn {
                Some(_) => vec![(args.turn.unwrap_or(1), turn_at(args.turn)?)],
                None => history
                    .turns
                    .iter()
                    .enumerate()
                    .map(|(index, turn)| (index + 1, turn))
                    .collect(),
            };
            for (number, turn) in turns
                .into_iter()
                .filter(|(_, turn)| !turn.changed.is_empty())
            {
                out.push_str(&format!("turn {number}: {}\n", turn.changed.join(", ")));
            }
            if out.is_empty() {
                out = "No edits are recorded in the history.".into();
            }
            out.push_str("\nThese are the files the Agent's edit tools named, from its history; shell commands may have changed others.");
            Ok(cut_at(&out, MAX_ANSWER_BYTES).to_owned())
        }
        _ => Err(format!("Unknown tool `{tool}`.")),
    }
}

/// Replaces the session's own folder and the home folder in text that
/// leaves this device (a remote source's answer), so its paths say `.` and
/// `~` instead. The rest of the text is the transcript as it is.
pub(crate) fn redact_folder(text: &str, workspace: &Path) -> String {
    // Match the full verbatim Windows path before its shorter display form.
    let mut text = text.replace(&*workspace.to_string_lossy(), ".");
    let simplified = dunce::simplified(workspace);
    if simplified != workspace {
        text = text.replace(&*simplified.to_string_lossy(), ".");
    }
    if let Some(home) = dirs::home_dir() {
        let home = home.to_string_lossy();
        if home.len() > 1 {
            text = text.replace(&*home, "~");
        }
    }
    text
}

// --- Histories ----------------------------------------------------------------

type CacheKeyV1 = (String, String, PathBuf);

static CACHE: Mutex<Vec<(CacheKeyV1, Instant, Arc<SourceHistoryV1>)>> = Mutex::new(Vec::new());

/// A session's history, read again at most every `CACHE_TTL`.
pub(crate) fn history(
    claude: &sessions::ClaudeSessionSourceV1,
    codex: &sessions::CodexSessionSourceV1,
    workspace: &Path,
    provider: &str,
    session_id: &str,
) -> AppResult<Arc<SourceHistoryV1>> {
    let key = (
        provider.to_owned(),
        session_id.to_owned(),
        workspace.to_path_buf(),
    );
    if let Some((_, _, history)) = CACHE
        .lock()
        .iter()
        .find(|(known, at, _)| *known == key && at.elapsed() < CACHE_TTL)
    {
        return Ok(history.clone());
    }
    let history = Arc::new(sessions::source_history(
        claude,
        codex,
        &[workspace.to_path_buf()],
        provider,
        session_id,
    )?);
    let mut cache = CACHE.lock();
    cache.retain(|(known, _, _)| *known != key);
    cache.push((key, Instant::now(), history.clone()));
    if cache.len() > CACHE_ENTRIES {
        cache.remove(0);
    }
    Ok(history)
}

// --- The loopback endpoint ----------------------------------------------------

#[derive(Deserialize)]
struct CallV1 {
    tool: String,
    #[serde(default)]
    arguments: Value,
}

async fn call(
    axum::extract::State(state): axum::extract::State<Arc<HostRuntime>>,
    headers: axum::http::HeaderMap,
    axum::Json(request): axum::Json<CallV1>,
) -> axum::Json<Value> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or("");
    let ended = || {
        axum::Json(
            json!({"error": "This conversation's turn has ended, or it may not read sources."}),
        )
    };
    let Some(used) = (!token.is_empty())
        .then(|| state.sources.token_use(token))
        .flatten()
    else {
        return ended();
    };
    let answer = match used {
        TokenUseV1::Conversation { key, task } => {
            // A turn that runs in another session than the one its
            // conversation's grant is bound to reads nothing.
            let session =
                task.and_then(|task| state.native_agents.lock().local_task_native_session(&task));
            if session.is_some_and(|session| {
                !state
                    .sources
                    .session_matches(&key, &session.session_id, None)
            }) {
                return ended();
            }
            answer_call(&state, &key, &request.tool, request.arguments, false).await
        }
        TokenUseV1::Relay {
            room_id,
            requester,
            task_id,
        } => {
            if !state.native_agents.lock().task_is_running(&task_id) {
                return ended();
            }
            match args_of(request.arguments) {
                Ok(args) => {
                    crate::commands::relay_source_read(
                        &state,
                        &room_id,
                        &requester,
                        &task_id,
                        &request.tool,
                        &args,
                    )
                    .await
                }
                Err(error) => Err(error),
            }
        }
    };
    axum::Json(match answer {
        Ok(text) => json!({"text": cut_at(&text, MAX_ANSWER_BYTES)}),
        Err(error) => json!({"error": error}),
    })
}

fn args_of(arguments: Value) -> Result<ToolArgsV1, String> {
    serde_json::from_value(if arguments.is_null() {
        json!({})
    } else {
        arguments
    })
    .map_err(|_| "Arguments are source, turn, from, part, offset and query.".to_string())
}

/// A read a paired device sends back for a turn this device's user started
/// there (`task_id`): answered from that conversation's grant here, only
/// while the task is still in flight on exactly that device. What leaves
/// this device names its folders `.` and its home folder `~`.
pub(crate) async fn answer_relay(
    state: &Arc<HostRuntime>,
    room_id: &str,
    asking_host_ref: &str,
    task_id: &str,
    tool: &str,
    args: ToolArgsV1,
) -> Result<String, RelayRefusalV1> {
    let key = state
        .sources
        .remote_run(task_id, room_id, asking_host_ref)
        .ok_or(RelayRefusalV1::NotAuthorized)?;
    let reported = {
        let agents = state.native_agents.lock();
        if !agents.remote_task_in_flight(task_id, room_id, asking_host_ref) {
            return Err(RelayRefusalV1::NotAuthorized);
        }
        agents.remote_task_native_session(task_id)
    };
    if reported.is_some_and(|session| {
        !state
            .sources
            .session_matches(&key, &session.session_id, Some(asking_host_ref))
    }) {
        return Err(RelayRefusalV1::NotAuthorized);
    }
    Ok(match answer_parsed(state, &key, tool, args, true).await {
        Ok(text) | Err(text) => text,
    })
}

/// Why a relayed read was not answered at all.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum RelayRefusalV1 {
    NotAuthorized,
}

async fn answer_call(
    state: &Arc<HostRuntime>,
    key: &str,
    tool: &str,
    arguments: Value,
    redact: bool,
) -> Result<String, String> {
    answer_parsed(state, key, tool, args_of(arguments)?, redact).await
}

async fn answer_parsed(
    state: &Arc<HostRuntime>,
    key: &str,
    tool: &str,
    args: ToolArgsV1,
    redact: bool,
) -> Result<String, String> {
    let sources = state.sources.list(key);
    if sources.is_empty() {
        return Err("No sessions are attached to this conversation any more.".into());
    }
    if tool == "sources" {
        let mut lines = Vec::new();
        for source in &sources {
            let line = describe(state, source).await;
            lines.push(match (&source.location, redact) {
                (SourceLocationV1::Local { folder }, true) => {
                    redact_folder(&line, Path::new(folder))
                }
                _ => line,
            });
        }
        return Ok(lines.join("\n"));
    }
    if !TOOLS.contains(&tool) {
        return Err(format!("Unknown tool `{tool}`."));
    }
    let id = args
        .source
        .clone()
        .ok_or("Name a `source` (S1, S2, …; see `sources`).")?;
    let source = sources
        .iter()
        .find(|source| source.id.eq_ignore_ascii_case(&id))
        .ok_or_else(|| format!("No source {id} is attached."))?;
    match &source.location {
        SourceLocationV1::Local { folder } => {
            let (claude, codex) = state.native_agents.lock().session_sources();
            let folder = PathBuf::from(folder);
            let provider = source.provider.clone();
            let session = source.session_id.clone();
            let tool = tool.to_owned();
            tokio::task::spawn_blocking(move || {
                let history = history(&claude, &codex, &folder, &provider, &session)
                    .map_err(|error| error.message())?;
                let answer = run_tool(&history, &tool, &args);
                if redact {
                    answer
                        .map(|text| redact_folder(&text, &folder))
                        .map_err(|text| redact_folder(&text, &folder))
                } else {
                    answer
                }
            })
            .await
            .map_err(|_| "Reading the session stopped unexpectedly.".to_string())?
        }
        SourceLocationV1::Remote {
            room_id,
            host_ref,
            scope_ref,
            ..
        } => {
            crate::commands::remote_source_read(
                state,
                room_id,
                host_ref,
                scope_ref,
                &source.provider,
                &source.session_id,
                tool,
                &args,
            )
            .await
        }
    }
}

/// One line of `sources`: the session as it stands now.
async fn describe(state: &Arc<HostRuntime>, source: &SourceV1) -> String {
    let head = format!(
        "{}: {} session \"{}\"",
        source.id,
        provider_name(&source.provider),
        source.title
    );
    match &source.location {
        SourceLocationV1::Local { folder } => {
            let (claude, codex) = state.native_agents.lock().session_sources();
            let workspaces = vec![PathBuf::from(folder)];
            let provider = source.provider.clone();
            let session = source.session_id.clone();
            let snapshot = tokio::task::spawn_blocking(move || {
                sessions::inspect(&claude, &codex, &workspaces, &provider, &session)
            })
            .await;
            match snapshot {
                Ok(Ok(snapshot)) => format!(
                    "{head}, this device, folder \"{}\": {} prompt(s), {} repl(ies); {}; last turn: {}.",
                    Path::new(folder).file_name().map_or_else(|| folder.clone(), |name| name.to_string_lossy().into_owned()),
                    snapshot.activity.user_turns,
                    snapshot.activity.agent_replies,
                    live_line(&snapshot.session.live.state),
                    serde_json::to_value(snapshot.session.last_turn.outcome).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_else(|| "unknown".into()),
                ),
                _ => format!("{head}, this device: it cannot be read now."),
            }
        }
        SourceLocationV1::Remote {
            device_label,
            folder_label,
            ..
        } => {
            format!("{head}, on {device_label}, folder \"{folder_label}\": read it with outline; that device checks its share on every read.")
        }
    }
}

fn live_line(state: &sessions::LiveStateV1) -> &'static str {
    match state {
        sessions::LiveStateV1::Running => "running now",
        sessions::LiveStateV1::Attached => "held open by a client, idle",
        sessions::LiveStateV1::NotRunning => "nothing has it open",
        sessions::LiveStateV1::Unknown => "whether something has it open is unknown",
    }
}

// --- The tools' server process ------------------------------------------------

/// In the server process: serves the tools when started as their server,
/// or answers one call from a shell (`CLI_ARG`).
pub(crate) fn run_if_requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    if first.as_deref() == Some(std::ffi::OsStr::new(CLI_ARG)) {
        let words: Vec<String> = args.map(|arg| arg.to_string_lossy().into_owned()).collect();
        let config = std::env::var_os(ENV_CONFIG).map(PathBuf::from);
        let code = match (cli_call(&words), config) {
            (Ok((tool, arguments)), Some(config)) => match forward(&config, &tool, &arguments) {
                Ok(text) => {
                    println!("{text}");
                    0
                }
                Err(error) => {
                    eprintln!("maris: {error}");
                    1
                }
            },
            (Ok(_), None) => {
                eprintln!("maris: no sources are open for this shell ({ENV_CONFIG} is not set); Maris sets it only while an Agent's turn may read sessions");
                2
            }
            (Err(error), _) => {
                eprintln!("maris: {error}");
                2
            }
        };
        std::process::exit(code);
    }
    if first.as_deref() != Some(std::ffi::OsStr::new(SERVER_ARG)) {
        return false;
    }
    let Some(config) = args.next().map(PathBuf::from) else {
        eprintln!("maris: {SERVER_ARG} needs the path of its configuration");
        std::process::exit(2);
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(stdin.lock(), stdout.lock(), &|tool, arguments| {
        forward(&config, tool, arguments)
    });
    true
}

/// A shell call: `<tool> [S1] [name=value…]`, names as the tools take them
/// (`source`, `turn`, `from`, `part`, `offset`, `query`).
pub(crate) fn cli_call(words: &[String]) -> Result<(String, Value), String> {
    const USAGE: &str = "usage: --maris-read <sources|outline|read|search|changes> [S1] [turn=N] [from=N] [part=all|prompt|reply|tools|changes] [offset=N] [query=TEXT]";
    let (tool, rest) = words.split_first().ok_or(USAGE)?;
    if !TOOLS.contains(&tool.as_str()) {
        return Err(USAGE.into());
    }
    let mut arguments = serde_json::Map::new();
    for word in rest {
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name, value),
            None if !arguments.contains_key("source") => ("source", word.as_str()),
            None => return Err(USAGE.into()),
        };
        let value = match name {
            "source" | "part" | "query" => Value::String(value.to_owned()),
            "turn" | "from" | "offset" => Value::from(
                value
                    .parse::<u64>()
                    .map_err(|_| format!("`{name}` is a number"))?,
            ),
            _ => return Err(USAGE.into()),
        };
        if arguments.insert(name.to_owned(), value).is_some() {
            return Err(format!("`{name}` is given twice"));
        }
    }
    Ok((tool.clone(), Value::Object(arguments)))
}

fn forward(config: &Path, tool: &str, arguments: &Value) -> Result<String, String> {
    let config: Value = std::fs::read_to_string(config)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or("Maris is not reachable.")?;
    let url = config
        .get("url")
        .and_then(Value::as_str)
        .ok_or("Maris is not reachable.")?;
    let token = config
        .get("token")
        .and_then(Value::as_str)
        .ok_or("Maris is not reachable.")?;
    let client = reqwest::blocking::Client::builder()
        .timeout(CALL_TIMEOUT)
        .build()
        .map_err(|_| "Maris is not reachable.")?;
    let answer: Value = client
        .post(url)
        .bearer_auth(token)
        .json(&json!({"tool": tool, "arguments": arguments}))
        .send()
        .and_then(|response| response.json())
        .map_err(|_| "Maris did not answer.".to_string())?;
    match (
        answer.get("text").and_then(Value::as_str),
        answer.get("error").and_then(Value::as_str),
    ) {
        (Some(text), _) => Ok(text.to_owned()),
        (_, Some(error)) => Err(error.to_owned()),
        _ => Err("Maris did not answer.".into()),
    }
}

fn tool_schema(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut schema = json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false},
    });
    // Claude can load the two common entry points without a ToolSearch turn.
    // The client's loading policy and the per-call grant checks still apply.
    if matches!(name, "outline" | "read") {
        schema["_meta"] = json!({"anthropic/alwaysLoad": true});
    }
    schema
}

fn tool_list() -> Value {
    let source = json!({"type": "string", "description": "S1, S2, … as `sources` lists them"});
    let turn = json!({"type": "integer", "minimum": 1, "description": "1 is the oldest turn"});
    json!([
        tool_schema("sources", "The earlier Agent sessions you may read for this conversation, with their current state.", json!({}), &[]),
        tool_schema("outline", "Turn previews: time, prompt excerpts, reply start, tool and file counts. … marks omitted content. Use read for exact text. Up to 100 turns.", json!({"source": source, "from": {"type": "integer", "minimum": 1}}), &["source"]),
        tool_schema("read", "One turn of a source in full: the prompt, the reply, its tool calls or the files its edits named (part), in pages.", json!({"source": source, "turn": turn, "part": {"type": "string", "enum": ["all", "prompt", "reply", "tools", "changes"]}, "offset": {"type": "integer", "minimum": 0}}), &["source", "turn"]),
        tool_schema("search", "Turns of a source that mention some text, with a short excerpt each.", json!({"source": source, "query": {"type": "string", "maxLength": MAX_QUERY}}), &["source", "query"]),
        tool_schema("changes", "The files a source's edit tools named, by turn (all turns, or one).", json!({"source": source, "turn": turn}), &["source"]),
    ])
}

/// Serves MCP over stdio: `initialize`, `tools/list`, `tools/call`.
pub(crate) fn serve(
    input: impl BufRead,
    mut output: impl Write,
    call: &dyn Fn(&str, &Value) -> Result<String, String>,
) {
    for line in input.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() || line.len() > 64 * 1024 {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = request.get("id").cloned() else {
            continue; // a notification
        };
        let result = match request.get("method").and_then(Value::as_str).unwrap_or("") {
            "initialize" => json!({
                "protocolVersion": request.pointer("/params/protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": SERVER, "version": env!("CARGO_PKG_VERSION")},
            }),
            "tools/list" => json!({"tools": tool_list()}),
            "tools/call" => {
                let name = request
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let arguments = request
                    .pointer("/params/arguments")
                    .cloned()
                    .unwrap_or(json!({}));
                match call(name, &arguments) {
                    Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                    Err(error) => {
                        json!({"content": [{"type": "text", "text": error}], "isError": true})
                    }
                }
            }
            "ping" => json!({}),
            _ => {
                let _ = writeln!(
                    output,
                    "{}",
                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not found"}})
                );
                let _ = output.flush();
                continue;
            }
        };
        let _ = writeln!(
            output,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "result": result})
        );
        let _ = output.flush();
    }
}

#[cfg(test)]
mod tests;
