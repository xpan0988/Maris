//! What a Companion does to keep its user's own work moving (§6.1, Act):
//! turns in a Place, continuing a session, and Sources with Continue with….
//! Each goes through the command the desk calls, with its own checks, after
//! the state version the phone read is checked again:
//!
//! - a Place's version covers its folder and the turn running there, so a
//!   turn is sent only into the folder the phone showed, as it showed it;
//! - a session's version covers where it ends and whether it can be
//!   continued now (the desk's "it must still end where you saw it");
//! - a conversation's Sources version covers which sessions it may read.
//!
//! A phone names a folder only by Place, and a session by Place, Agent and
//! id: nothing it sends is a path.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use maris_companion::SessionRefV1;
use serde_json::{json, Value};

use super::dispatch::{as_json, version};
use crate::{
    error::{AppError, AppResult},
    host_runtime::HostRuntime as AppState,
    native_agent::{
        sessions::{self, NativeSessionContinueV1, NativeSessionSnapshotV1, NativeSessionV1},
        NativeAgentTaskStatusV1, NativeSessionOptionsV1,
    },
    places::{self, PlaceV1},
    runs::ProviderV1,
    sources::{SourceInputV1, SourceLocationV1, SourceV1},
};

/// A Place's version: its folder, and the turn running there if any.
pub(crate) fn place_version(state: &AppState, place: &PlaceV1) -> String {
    let running = state
        .native_agents
        .lock()
        .running_turn(Path::new(&place.folder))
        .map(|turn| turn.task_id)
        .unwrap_or_default();
    version("place", &[&place.place_id, &place.folder, &running])
}

/// A session's version: where it ends, and whether it can be continued.
pub(crate) fn session_version(session: &NativeSessionV1) -> String {
    version(
        "session",
        &[
            session.provider,
            &session.session_id,
            session.last_turn.marker.as_deref().unwrap_or(""),
            &as_json(&session.resume.verdict),
        ],
    )
}

/// A conversation's Sources version: which sessions it may read.
pub(crate) fn sources_version(key: &str, sources: &[SourceV1]) -> String {
    let mut fields = vec![key.to_owned()];
    for source in sources {
        fields.extend([source.id.clone(), source.provider.clone(), source.session_id.clone(), as_json(&source.location)]);
    }
    version("sources", &fields.iter().map(String::as_str).collect::<Vec<_>>())
}

fn provider(agent: &str) -> AppResult<ProviderV1> {
    match agent {
        sessions::PROVIDER_CODEX => Ok(ProviderV1::Codex),
        sessions::PROVIDER_CLAUDE_CODE => Ok(ProviderV1::ClaudeCode),
        _ => Err(AppError::InvalidInput("Unknown native Agent provider.".into())),
    }
}

fn options(model: &Option<String>, effort: &Option<String>) -> NativeSessionOptionsV1 {
    NativeSessionOptionsV1 { model: model.clone(), effort: effort.clone() }
}

/// A Place and the one folder discovery may look in for it.
fn place_folder(state: &AppState, place_id: &str) -> AppResult<(PlaceV1, PathBuf)> {
    let place = places::resolve(&state.paths, place_id)?;
    let mut folders = sessions::authorized_workspaces(&state.paths, std::slice::from_ref(&place.folder))?;
    Ok((place, folders.remove(0)))
}

/// The session a phone named, read as the desk reads it.
pub(crate) fn session(state: &AppState, named: &SessionRefV1) -> AppResult<(PlaceV1, NativeSessionSnapshotV1)> {
    provider(&named.agent)?;
    let (place, folder) = place_folder(state, &named.place_id)?;
    let (claude, codex) = state.native_agents.lock().session_sources();
    let snapshot = sessions::inspect(&claude, &codex, &[folder], &named.agent, &named.session_id)?;
    Ok((place, snapshot))
}

/// The Place a turn goes to, with its current version.
pub(crate) fn place(state: &AppState, place_id: &str) -> AppResult<(PlaceV1, String)> {
    let place = places::resolve(&state.paths, place_id)?;
    let version = place_version(state, &place);
    Ok((place, version))
}

/// A turn in a Place: `start_native_codex_task` or
/// `start_native_claude_code_task`, as the desk's composer calls them. The
/// Place becomes the most recently used, as it does at the desk.
pub(crate) fn turn(
    state: &Arc<AppState>,
    place: &PlaceV1,
    agent: &str,
    text: &str,
    new: bool,
    model: &Option<String>,
    effort: &Option<String>,
    conversation_id: Option<&str>,
) -> AppResult<NativeAgentTaskStatusV1> {
    let provider = provider(agent)?;
    let status = crate::runs::start_local_turn(
        state,
        provider,
        Path::new(&place.folder),
        text,
        new,
        &options(model, effort),
        conversation_id,
    )?;
    let _ = places::remember(&state.paths, &place.folder);
    Ok(status)
}

/// `continue_native_session`, with the end the phone saw (its version was
/// checked against this snapshot).
pub(crate) fn continue_session(
    state: &AppState,
    named: &SessionRefV1,
    snapshot: &NativeSessionSnapshotV1,
    text: &str,
    model: &Option<String>,
    effort: &Option<String>,
) -> Result<NativeAgentTaskStatusV1, String> {
    let (place, _) = place_folder(state, &named.place_id).map_err(|error| error.message())?;
    crate::commands::continue_native_session_for(
        state,
        NativeSessionContinueV1 {
            workspaces: vec![place.folder],
            provider: named.agent.clone(),
            session_id: named.session_id.clone(),
            prompt: text.to_owned(),
            expected_marker: snapshot.session.last_turn.marker.clone(),
            options: options(model, effort),
        },
    )
}

/// A conversation's grant key, its Sources and their version.
pub(crate) fn conversation(state: &AppState, conversation_id: &str) -> AppResult<(String, Vec<SourceV1>, String)> {
    let key = crate::sources::conversation_key(conversation_id)?;
    let sources = state.sources.list(&key);
    let version = sources_version(&key, &sources);
    Ok((key, sources, version))
}

/// `list_conversation_sources` and `get_conversation_lineage`.
pub(crate) fn conversation_sources(state: &AppState, conversation_id: &str) -> AppResult<Value> {
    let (key, sources, version) = conversation(state, conversation_id)?;
    Ok(json!({
        "sources": sources,
        "continues": state.sources.conversation_lineage(&key),
        "stateVersion": version,
    }))
}

/// What a Source is, for a session on this Host the phone named.
fn source_input(snapshot: &NativeSessionSnapshotV1) -> SourceInputV1 {
    let session = &snapshot.session;
    SourceInputV1 {
        provider: session.provider.to_owned(),
        session_id: session.session_id.clone(),
        title: session.title.clone().unwrap_or_default(),
        location: SourceLocationV1::Local { folder: session.workspace.clone() },
    }
}

fn sources_answer(key: &str, sources: Vec<SourceV1>) -> Value {
    let version = sources_version(key, &sources);
    json!({ "sources": sources, "stateVersion": version })
}

/// `attach_conversation_source`.
pub(crate) fn attach(state: &AppState, key: &str, source: &SessionRefV1) -> AppResult<Value> {
    let (_, snapshot) = session(state, source)?;
    let sources = state.sources.attach(&state.paths, key, source_input(&snapshot))?;
    Ok(sources_answer(key, sources))
}

/// `detach_conversation_source`.
pub(crate) fn detach(state: &AppState, key: &str, source_id: Option<&str>) -> AppResult<Value> {
    let sources = state.sources.detach(key, source_id)?;
    Ok(sources_answer(key, sources))
}

/// `continue_session_with`, for a conversation in a Place on this Host,
/// named as the desk names it.
pub(crate) fn continue_with(state: &AppState, key: &str, agent: &str, place_id: &str, source: &SessionRefV1) -> AppResult<Value> {
    provider(agent)?;
    let place = places::resolve(&state.paths, place_id)?;
    let (_, snapshot) = session(state, source)?;
    let label = format!("folder \u{201c}{}\u{201d} on this device", place.name);
    let sources = state.sources.continue_with(&state.paths, key, source_input(&snapshot), agent, &label)?;
    Ok(sources_answer(key, sources))
}
