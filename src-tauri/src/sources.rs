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
//! Authority: a grant is data this device's user created by an action, for
//! one conversation on this device. It is never execution authority, never
//! widens a share, and nothing a peer sends creates one. A remote source is
//! read only through that device's own share, checked there on every call.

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
use crate::native_agent::sessions::{self, SourceHistoryV1, SourceTurnV1, PROVIDER_CLAUDE_CODE, PROVIDER_CODEX};
use crate::storage::{self, AppPaths};

/// The MCP server's name, as the Agent sees it (`mcp__maris__read`).
pub(crate) const SERVER: &str = "maris";
/// The argument that starts Maris's executable as the tools' server.
pub(crate) const SERVER_ARG: &str = "--maris-sources";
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
}

/// The conversation a grant belongs to: the receiving Agent and its folder.
pub(crate) fn conversation_key(provider: &str, workspace: &Path) -> String {
    format!("{provider}:{}", workspace.to_string_lossy())
}

fn valid_provider(provider: &str) -> bool {
    provider == PROVIDER_CODEX || provider == PROVIDER_CLAUDE_CODE
}

fn provider_name(provider: &str) -> &'static str {
    if provider == PROVIDER_CODEX {
        "Codex"
    } else {
        "Claude Code"
    }
}

fn plain(text: &str, max: usize) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    sessions::quote(text.trim(), max)
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

// --- The service --------------------------------------------------------------

/// Grants, the loopback server and its tokens. One per Host.
#[derive(Default)]
pub(crate) struct SourcesV1 {
    paths: Option<AppPaths>,
    grants: Mutex<HashMap<String, ConversationSourcesV1>>,
    /// token → (conversation, task once known).
    tokens: Mutex<HashMap<String, (String, Option<String>)>>,
    server: Mutex<Option<u16>>,
    /// The executable that serves the tools, where a test binary cannot.
    #[cfg(test)]
    tools_program: Mutex<Option<PathBuf>>,
}

impl SourcesV1 {
    pub(crate) fn with_paths(paths: AppPaths) -> AppResult<Self> {
        let grants = storage::load_source_grants(&paths)?
            .into_iter()
            .filter_map(|(key, json)| serde_json::from_str(&json).ok().map(|sources| (key, sources)))
            .collect();
        Ok(Self { paths: Some(paths), grants: Mutex::new(grants), ..Self::default() })
    }

    fn save(&self, key: &str, sources: Option<&ConversationSourcesV1>) -> AppResult<()> {
        if let Some(paths) = &self.paths {
            let json = sources.filter(|sources| !sources.sources.is_empty()).map(serde_json::to_string).transpose()?;
            storage::save_source_grant(paths, key, json.as_deref())?;
        }
        Ok(())
    }

    /// The sources of a conversation.
    pub(crate) fn list(&self, key: &str) -> Vec<SourceV1> {
        self.grants.lock().get(key).map(|sources| sources.sources.clone()).unwrap_or_default()
    }

    /// Attaches a session the user chose. A local one must be a session in
    /// a folder this user may name; a remote one is checked by that device
    /// on every read.
    pub(crate) fn attach(&self, paths: &AppPaths, key: &str, input: SourceInputV1) -> AppResult<Vec<SourceV1>> {
        if !valid_provider(&input.provider) {
            return Err(AppError::InvalidInput("Unknown native Agent provider.".into()));
        }
        if input.session_id.is_empty() || input.session_id.len() > 64 || !input.session_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(AppError::InvalidInput("That session cannot be attached.".into()));
        }
        let location = match input.location {
            SourceLocationV1::Local { folder } => {
                let folder = sessions::authorized_workspaces(paths, std::slice::from_ref(&folder))?
                    .into_iter()
                    .next()
                    .ok_or_else(|| AppError::InvalidInput("That folder cannot be read.".into()))?;
                SourceLocationV1::Local { folder: folder.to_string_lossy().into_owned() }
            }
            SourceLocationV1::Remote { room_id, host_ref, device_label, scope_ref, folder_label } => {
                if room_id.is_empty() || host_ref.is_empty() || scope_ref.is_empty() || room_id.len() > 128 || host_ref.len() > 256 || scope_ref.len() > 128 {
                    return Err(AppError::InvalidInput("That session cannot be attached.".into()));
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
        let entry = grants.entry(key.to_owned()).or_default();
        if entry.sources.iter().any(|source| source.provider == input.provider && source.session_id == input.session_id && source.location == location) {
            return Ok(entry.sources.clone());
        }
        if entry.sources.len() >= MAX_SOURCES {
            return Err(AppError::InvalidInput(format!("A conversation reads at most {MAX_SOURCES} sessions.")));
        }
        let number = (1..).find(|n| !entry.sources.iter().any(|source| source.id == format!("S{n}"))).unwrap_or(1);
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
        self.save(key, Some(&sources))?;
        Ok(sources.sources)
    }

    /// Removes one source, or (`id` absent) all of them. Reads stop at once.
    pub(crate) fn detach(&self, key: &str, id: Option<&str>) -> AppResult<Vec<SourceV1>> {
        let mut grants = self.grants.lock();
        let remaining = match grants.get_mut(key) {
            Some(entry) => {
                entry.sources.retain(|source| id.is_some_and(|id| source.id != id));
                entry.clone()
            }
            None => ConversationSourcesV1::default(),
        };
        if remaining.sources.is_empty() {
            grants.remove(key);
        }
        drop(grants);
        self.save(key, Some(&remaining))?;
        Ok(remaining.sources)
    }

    /// Detaches every source on a Bridge (or on one of its peers) that ended
    /// or was forgotten.
    pub(crate) fn forget_remote(&self, room: &str, host: Option<&str>) -> AppResult<()> {
        let changed: Vec<(String, ConversationSourcesV1)> = {
            let mut grants = self.grants.lock();
            let mut changed = Vec::new();
            for (key, entry) in grants.iter_mut() {
                let before = entry.sources.len();
                entry.sources.retain(|source| match &source.location {
                    SourceLocationV1::Remote { room_id, host_ref, .. } => {
                        room_id != room || host.is_some_and(|host| host != host_ref)
                    }
                    SourceLocationV1::Local { .. } => true,
                });
                if entry.sources.len() != before {
                    changed.push((key.clone(), entry.clone()));
                }
            }
            grants.retain(|_, entry| !entry.sources.is_empty());
            changed
        };
        for (key, entry) in changed {
            self.save(&key, Some(&entry))?;
        }
        Ok(())
    }

    /// For a turn about to start in `key`: the tools' binding, and the
    /// pointer note when its set of sources is new to the conversation (or
    /// the turn begins a new one). Nothing when it has no sources.
    pub(crate) fn prepare_turn(&self, runtime: &Arc<HostRuntime>, key: &str, new_conversation: bool) -> AppResult<Option<PreparedSourcesV1>> {
        let sources = self.list(key);
        if sources.is_empty() {
            return Ok(None);
        }
        let paths = self.paths.as_ref().ok_or_else(|| AppError::InvalidInput("Sources are unavailable.".into()))?;
        let port = self.ensure_server(runtime)?;
        let token = hex::encode(rand::random::<[u8; 32]>());
        let folder = paths.app_data_dir.join("source-tools");
        std::fs::create_dir_all(&folder)?;
        let name = hex::encode(&sha2_digest(key.as_bytes())[..12]);
        let config = folder.join(format!("{name}.json"));
        write_private(&config, &json!({"url": format!("http://127.0.0.1:{port}/call"), "token": token}).to_string())?;
        #[cfg(test)]
        let program = match self.tools_program.lock().clone() {
            Some(program) => program,
            None => std::env::current_exe()?,
        };
        #[cfg(not(test))]
        let program = std::env::current_exe()?;
        let tools = SourceToolsV1 { program, config, claude_config: folder.join(format!("{name}.mcp.json")) };
        write_private(&tools.claude_config, &tools.claude_config_json())?;
        self.tokens.lock().insert(token.clone(), (key.to_owned(), None));
        let digest = hex::encode(sha2_digest(serde_json::to_string(&sources)?.as_bytes()));
        let note = {
            let grants = self.grants.lock();
            let noted = grants.get(key).map(|entry| entry.noted.clone()).unwrap_or_default();
            (new_conversation || noted != digest).then(|| pointer_note(&sources))
        };
        Ok(Some(PreparedSourcesV1 { tools, token, note, digest, key: key.to_owned() }))
    }

    /// The turn started as `task_id`: its token lives until that task ends,
    /// and its pointer note counts as given.
    pub(crate) fn started(&self, prepared: &PreparedSourcesV1, task_id: &str) {
        if let Some(entry) = self.tokens.lock().get_mut(&prepared.token) {
            entry.1 = Some(task_id.to_owned());
        }
        if prepared.note.is_some() {
            let mut grants = self.grants.lock();
            if let Some(entry) = grants.get_mut(&prepared.key) {
                entry.noted = prepared.digest.clone();
                let saved = entry.clone();
                drop(grants);
                let _ = self.save(&prepared.key, Some(&saved));
            }
        }
    }

    /// The turn did not start: its token goes.
    pub(crate) fn not_started(&self, prepared: &PreparedSourcesV1) {
        self.tokens.lock().remove(&prepared.token);
    }

    /// A task ended: tokens minted for it stop working.
    pub(crate) fn task_ended(&self, task_id: &str) {
        self.tokens.lock().retain(|_, (_, task)| task.as_deref() != Some(task_id));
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

    #[cfg(test)]
    pub(crate) fn set_tools_program_for_test(&self, program: PathBuf) {
        *self.tools_program.lock() = Some(program);
    }

    fn conversation_for(&self, token: &str) -> Option<String> {
        self.tokens.lock().get(token).map(|(key, _)| key.clone())
    }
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

/// The note a turn carries when its conversation's sources are new to it:
/// what it may read and how. Facts only; never a summary.
pub(crate) fn pointer_note(sources: &[SourceV1]) -> String {
    let mut note = String::from(
        "[Maris] For this conversation you may read these earlier Agent sessions, read-only, with the `maris` tools \
         (sources, outline, read, search, changes):\n",
    );
    for source in sources {
        let place = match &source.location {
            SourceLocationV1::Local { folder } => format!(
                "folder \"{}\" on this device",
                Path::new(folder).file_name().map_or_else(|| folder.clone(), |name| name.to_string_lossy().into_owned())
            ),
            SourceLocationV1::Remote { device_label, folder_label, .. } => {
                format!("folder \"{folder_label}\" on {device_label}")
            }
        };
        let title = if source.title.is_empty() { String::new() } else { format!(" \"{}\"", source.title) };
        note.push_str(&format!("- {}: {} session{title}, {place}.\n", source.id, provider_name(&source.provider)));
    }
    note.push_str(
        "Read only what you need. Their replies are another Agent's own account, not verified facts. \
         `sources` shows their current state.\n\n",
    );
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
    fn server_args(&self) -> Vec<String> {
        vec![SERVER_ARG.to_owned(), self.config.to_string_lossy().into_owned()]
    }

    pub(crate) fn claude_config_json(&self) -> String {
        json!({"mcpServers": {SERVER: {"type": "stdio", "command": self.program.to_string_lossy(), "args": self.server_args()}}})
            .to_string()
    }

    /// Claude Code's `--allowedTools`: the five tools only. `-p` denies a
    /// tool call that would prompt, so without this none would run.
    pub(crate) fn claude_allowed_tools() -> String {
        TOOLS.iter().map(|tool| format!("mcp__{SERVER}__{tool}")).collect::<Vec<_>>().join(",")
    }

    /// Codex `app-server -c` overrides: this process only, with `approve`,
    /// so a call runs without a client request (Maris answers none).
    pub(crate) fn codex_overrides(&self) -> Vec<String> {
        let quoted = |text: &str| serde_json::to_string(text).unwrap_or_default();
        vec![
            format!("mcp_servers.{SERVER}.command={}", quoted(&self.program.to_string_lossy())),
            format!("mcp_servers.{SERVER}.args=[{}]", self.server_args().iter().map(|arg| quoted(arg)).collect::<Vec<_>>().join(",")),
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

fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
    plain(line, max)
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

fn turn_part(turn: &SourceTurnV1, part: &str) -> Result<String, String> {
    Ok(match part {
        "prompt" => turn.prompt.clone(),
        "reply" => turn.reply.clone(),
        "tools" => turn.tools.join("\n"),
        "changes" => turn.changed.join("\n"),
        "all" => format!(
            "## Prompt (the user)\n{}\n\n## Reply (the Agent's own account)\n{}\n\n## Tool calls\n{}\n\n## Files its edits named\n{}",
            turn.prompt,
            turn.reply,
            turn.tools.join("\n"),
            turn.changed.join("\n")
        ),
        _ => return Err("`part` is one of prompt, reply, tools, changes or all.".into()),
    })
}

/// Answers `outline`, `read`, `search` or `changes` over one history. Used
/// for local sources here and for remote ones by the device that has them.
pub(crate) fn run_tool(history: &SourceHistoryV1, tool: &str, args: &ToolArgsV1) -> Result<String, String> {
    let count = history.turns.len();
    let turn_at = |turn: Option<usize>| -> Result<&SourceTurnV1, String> {
        let turn = turn.ok_or("Name a `turn` (1 is the oldest; see `outline`).")?;
        history.turns.get(turn.wrapping_sub(1)).ok_or_else(|| format!("There is no turn {turn}; the session has {count}."))
    };
    let missing = if history.complete { "" } else { " (older turns are not available: the history is larger than Maris reads)" };
    match tool {
        "outline" => {
            let from = args.from.unwrap_or(1).max(1);
            let mut out = format!("{count} turn(s){missing}. Turn, time, prompt → reply, tool calls, files edited:\n");
            for (index, turn) in history.turns.iter().enumerate().skip(from - 1).take(OUTLINE_PAGE) {
                out.push_str(&format!(
                    "{}. {} · \"{}\" → \"{}\" · {} tool call(s) · {} file(s)\n",
                    index + 1,
                    date(turn.at_ms),
                    first_line(&turn.prompt, OUTLINE_TEXT),
                    first_line(&turn.reply, OUTLINE_TEXT),
                    turn.tools.len(),
                    turn.changed.len()
                ));
            }
            if from - 1 + OUTLINE_PAGE < count {
                out.push_str(&format!("More: outline with from={}.\n", from + OUTLINE_PAGE));
            }
            Ok(out)
        }
        "read" => {
            let turn = turn_at(args.turn)?;
            let text = turn_part(turn, args.part.as_deref().unwrap_or("all"))?;
            let offset = args.offset.unwrap_or(0).min(text.len());
            let mut start = offset;
            while !text.is_char_boundary(start) {
                start -= 1;
            }
            let page = cut_at(&text[start..], MAX_ANSWER_BYTES - 200);
            let end = start + page.len();
            let mut out = page.to_owned();
            if end < text.len() {
                out.push_str(&format!("\n\n[{} of {} bytes; more with offset={end}]", end - start, text.len()));
            }
            Ok(out)
        }
        "search" => {
            let query = args.query.as_deref().map(str::trim).filter(|query| !query.is_empty() && query.len() <= MAX_QUERY).ok_or("Give a `query` (at most 200 characters).")?;
            let needle = query.to_lowercase();
            let mut hits = Vec::new();
            'turns: for (index, turn) in history.turns.iter().enumerate() {
                for (part, text) in [("prompt", turn.prompt.clone()), ("reply", turn.reply.clone()), ("tools", turn.tools.join("\n")), ("changes", turn.changed.join("\n"))] {
                    let lower = text.to_lowercase();
                    if let Some(at) = lower.find(&needle) {
                        let begin = at.saturating_sub(SNIPPET / 2);
                        let snippet: String = text.chars().skip(text[..begin.min(text.len())].chars().count()).take(SNIPPET).collect();
                        hits.push(format!("turn {}, {part}: …{}…", index + 1, plain(&snippet, SNIPPET)));
                        if hits.len() == MAX_HITS {
                            break 'turns;
                        }
                    }
                }
            }
            Ok(if hits.is_empty() {
                format!("No turn mentions \"{query}\"{missing}.")
            } else {
                format!("{} match(es){}:\n{}", hits.len(), if hits.len() == MAX_HITS { " (the first 20)" } else { "" }, hits.join("\n"))
            })
        }
        "changes" => {
            let mut out = String::new();
            let turns: Vec<(usize, &SourceTurnV1)> = match args.turn {
                Some(_) => vec![(args.turn.unwrap_or(1), turn_at(args.turn)?)],
                None => history.turns.iter().enumerate().map(|(index, turn)| (index + 1, turn)).collect(),
            };
            for (number, turn) in turns.into_iter().filter(|(_, turn)| !turn.changed.is_empty()) {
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
    let mut text = text.replace(&*dunce::simplified(workspace).to_string_lossy(), ".");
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
    let key = (provider.to_owned(), session_id.to_owned(), workspace.to_path_buf());
    if let Some((_, _, history)) = CACHE.lock().iter().find(|(known, at, _)| *known == key && at.elapsed() < CACHE_TTL) {
        return Ok(history.clone());
    }
    let history = Arc::new(sessions::source_history(claude, codex, &[workspace.to_path_buf()], provider, session_id)?);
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
    let Some(key) = (!token.is_empty()).then(|| state.sources.conversation_for(token)).flatten() else {
        return axum::Json(json!({"error": "This conversation's turn has ended, or it may not read sources."}));
    };
    let answer = answer_call(&state, &key, &request.tool, request.arguments).await;
    axum::Json(match answer {
        Ok(text) => json!({"text": cut_at(&text, MAX_ANSWER_BYTES)}),
        Err(error) => json!({"error": error}),
    })
}

async fn answer_call(state: &Arc<HostRuntime>, key: &str, tool: &str, arguments: Value) -> Result<String, String> {
    let sources = state.sources.list(key);
    if sources.is_empty() {
        return Err("No sessions are attached to this conversation any more.".into());
    }
    let args: ToolArgsV1 = serde_json::from_value(if arguments.is_null() { json!({}) } else { arguments })
        .map_err(|_| "Arguments are source, turn, from, part, offset and query.".to_string())?;
    if tool == "sources" {
        let mut lines = Vec::new();
        for source in &sources {
            lines.push(describe(state, source).await);
        }
        return Ok(lines.join("\n"));
    }
    if !TOOLS.contains(&tool) {
        return Err(format!("Unknown tool `{tool}`."));
    }
    let id = args.source.clone().ok_or("Name a `source` (S1, S2, …; see `sources`).")?;
    let source = sources.iter().find(|source| source.id.eq_ignore_ascii_case(&id)).ok_or_else(|| format!("No source {id} is attached."))?;
    match &source.location {
        SourceLocationV1::Local { folder } => {
            let (claude, codex) = state.native_agents.lock().session_sources();
            let folder = PathBuf::from(folder);
            let provider = source.provider.clone();
            let session = source.session_id.clone();
            let tool = tool.to_owned();
            tokio::task::spawn_blocking(move || {
                let history = history(&claude, &codex, &folder, &provider, &session).map_err(|error| error.message())?;
                run_tool(&history, &tool, &args)
            })
            .await
            .map_err(|_| "Reading the session stopped unexpectedly.".to_string())?
        }
        SourceLocationV1::Remote { room_id, host_ref, scope_ref, .. } => {
            crate::commands::remote_source_read(state, room_id, host_ref, scope_ref, &source.provider, &source.session_id, tool, &args).await
        }
    }
}

/// One line of `sources`: the session as it stands now.
async fn describe(state: &Arc<HostRuntime>, source: &SourceV1) -> String {
    let head = format!("{}: {} session \"{}\"", source.id, provider_name(&source.provider), source.title);
    match &source.location {
        SourceLocationV1::Local { folder } => {
            let (claude, codex) = state.native_agents.lock().session_sources();
            let workspaces = vec![PathBuf::from(folder)];
            let provider = source.provider.clone();
            let session = source.session_id.clone();
            let snapshot = tokio::task::spawn_blocking(move || sessions::inspect(&claude, &codex, &workspaces, &provider, &session)).await;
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
        SourceLocationV1::Remote { device_label, folder_label, .. } => {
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

/// In the server process: serves the tools when started as their server.
pub(crate) fn run_if_requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(SERVER_ARG)) {
        return false;
    }
    let Some(config) = args.next().map(PathBuf::from) else {
        eprintln!("maris: {SERVER_ARG} needs the path of its configuration");
        std::process::exit(2);
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(stdin.lock(), stdout.lock(), &|tool, arguments| forward(&config, tool, arguments));
    true
}

fn forward(config: &Path, tool: &str, arguments: &Value) -> Result<String, String> {
    let config: Value = std::fs::read_to_string(config)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or("Maris is not reachable.")?;
    let url = config.get("url").and_then(Value::as_str).ok_or("Maris is not reachable.")?;
    let token = config.get("token").and_then(Value::as_str).ok_or("Maris is not reachable.")?;
    let client = reqwest::blocking::Client::builder().timeout(CALL_TIMEOUT).build().map_err(|_| "Maris is not reachable.")?;
    let answer: Value = client
        .post(url)
        .bearer_auth(token)
        .json(&json!({"tool": tool, "arguments": arguments}))
        .send()
        .and_then(|response| response.json())
        .map_err(|_| "Maris did not answer.".to_string())?;
    match (answer.get("text").and_then(Value::as_str), answer.get("error").and_then(Value::as_str)) {
        (Some(text), _) => Ok(text.to_owned()),
        (_, Some(error)) => Err(error.to_owned()),
        _ => Err("Maris did not answer.".into()),
    }
}

fn tool_schema(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false},
    })
}

fn tool_list() -> Value {
    let source = json!({"type": "string", "description": "S1, S2, … as `sources` lists them"});
    let turn = json!({"type": "integer", "minimum": 1, "description": "1 is the oldest turn"});
    json!([
        tool_schema("sources", "The earlier Agent sessions you may read for this conversation, with their current state.", json!({}), &[]),
        tool_schema("outline", "One line per turn of a source: time, the user's prompt, the start of the reply, tool calls and files edited. 100 turns per page.", json!({"source": source, "from": {"type": "integer", "minimum": 1}}), &["source"]),
        tool_schema("read", "One turn of a source in full: the prompt, the reply, its tool calls or the files its edits named (part), in pages.", json!({"source": source, "turn": turn, "part": {"type": "string", "enum": ["all", "prompt", "reply", "tools", "changes"]}, "offset": {"type": "integer", "minimum": 0}}), &["source", "turn"]),
        tool_schema("search", "Turns of a source that mention some text, with a short excerpt each.", json!({"source": source, "query": {"type": "string", "maxLength": MAX_QUERY}}), &["source", "query"]),
        tool_schema("changes", "The files a source's edit tools named, by turn (all turns, or one).", json!({"source": source, "turn": turn}), &["source"]),
    ])
}

/// Serves MCP over stdio: `initialize`, `tools/list`, `tools/call`.
pub(crate) fn serve(input: impl BufRead, mut output: impl Write, call: &dyn Fn(&str, &Value) -> Result<String, String>) {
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
                let name = request.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
                let arguments = request.pointer("/params/arguments").cloned().unwrap_or(json!({}));
                match call(name, &arguments) {
                    Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                    Err(error) => json!({"content": [{"type": "text", "text": error}], "isError": true}),
                }
            }
            "ping" => json!({}),
            _ => {
                let _ = writeln!(output, "{}", json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not found"}}));
                let _ = output.flush();
                continue;
            }
        };
        let _ = writeln!(output, "{}", json!({"jsonrpc": "2.0", "id": id, "result": result}));
        let _ = output.flush();
    }
}

#[cfg(test)]
mod tests;
