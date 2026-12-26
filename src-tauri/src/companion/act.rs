//! What a Companion does to keep its user's own work moving (§6.1, Act):
//! turns in a place, continuing a session, and Sources with Continue with….
//! A place is a Place of this Host or a folder another device shares with
//! it (`super::shared`). Each goes through the command the desk calls, with
//! its own checks, after the state version the phone read is checked again:
//!
//! - a Place's version covers its folder and the turn running there; a
//!   shared place's, the share as that device states it;
//! - a session's version covers where it ends and whether it can be
//!   continued (the desk's "it must still end where you saw it");
//! - a conversation's Sources version covers which sessions it may read.
//!
//! A phone names a folder only by Place or share, and a session by its
//! place, Agent and id: nothing it sends is a path.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use maris_companion::{PlaceRefV1, SessionRefV1};
use serde_json::{json, Value};

use super::dispatch::{as_json, version};
use super::shared;
use crate::{
    error::{AppError, AppResult},
    host_runtime::HostRuntime as AppState,
    native_agent::{
        sessions::{
            self, remote::RemoteScopeV1, remote::RemoteSnapshotV1, NativeSessionContinueV1,
            NativeSessionSnapshotV1, NativeSessionV1,
        },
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
        fields.extend([
            source.id.clone(),
            source.provider.clone(),
            source.session_id.clone(),
            as_json(&source.location),
        ]);
    }
    version(
        "sources",
        &fields.iter().map(String::as_str).collect::<Vec<_>>(),
    )
}

fn provider(agent: &str) -> AppResult<ProviderV1> {
    match agent {
        sessions::PROVIDER_DSH => Ok(ProviderV1::Dsh),
        sessions::PROVIDER_CODEX => Ok(ProviderV1::Codex),
        sessions::PROVIDER_CLAUDE_CODE => Ok(ProviderV1::ClaudeCode),
        _ => Err(AppError::InvalidInput(
            "Unknown native Agent provider.".into(),
        )),
    }
}

fn options(model: &Option<String>, effort: &Option<String>) -> NativeSessionOptionsV1 {
    NativeSessionOptionsV1 {
        model: model.clone(),
        effort: effort.clone(),
    }
}

/// A Place and the one folder discovery may look in for it.
fn place_folder(state: &AppState, place_id: &str) -> AppResult<(PlaceV1, PathBuf)> {
    let place = places::resolve(&state.paths, place_id)?;
    let mut folders =
        sessions::authorized_workspaces(&state.paths, std::slice::from_ref(&place.folder))?;
    Ok((place, folders.remove(0)))
}

/// A place as it stands now.
pub(crate) enum ResolvedPlaceV1 {
    Here(PlaceV1),
    Shared {
        bridge_id: String,
        host_ref: String,
        scope: RemoteScopeV1,
    },
}

impl ResolvedPlaceV1 {
    /// How the desk words it for Continue with….
    fn label(&self, state: &AppState) -> String {
        match self {
            Self::Here(place) => format!("folder \u{201c}{}\u{201d} on this device", place.name),
            Self::Shared {
                bridge_id,
                host_ref,
                scope,
            } => {
                format!(
                    "folder \u{201c}{}\u{201d} on {}",
                    scope.label,
                    shared::device_label(state, bridge_id, host_ref)
                )
            }
        }
    }
}

/// The place a phone named, with its current version.
pub(crate) fn place(
    state: &Arc<AppState>,
    named: &PlaceRefV1,
) -> AppResult<(ResolvedPlaceV1, String)> {
    match named {
        PlaceRefV1::Here { place_id } => {
            let place = places::resolve(&state.paths, place_id)?;
            let version = place_version(state, &place);
            Ok((ResolvedPlaceV1::Here(place), version))
        }
        PlaceRefV1::Shared {
            bridge_id,
            host_ref,
            scope_ref,
        } => {
            let scope = shared::scope(state, bridge_id, host_ref, scope_ref)?;
            let version = shared::shared_place_version(bridge_id, host_ref, &scope);
            Ok((
                ResolvedPlaceV1::Shared {
                    bridge_id: bridge_id.clone(),
                    host_ref: host_ref.clone(),
                    scope,
                },
                version,
            ))
        }
    }
}

/// A turn in a place: here, `start_native_codex_task` or
/// `start_native_claude_code_task` as the desk's composer calls them (the
/// Place becomes the most recently used, as at the desk); on another device,
/// its remote counterparts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn turn(
    state: &Arc<AppState>,
    place: &ResolvedPlaceV1,
    agent: &str,
    text: &str,
    new: bool,
    model: &Option<String>,
    effort: &Option<String>,
    conversation_id: Option<&str>,
) -> AppResult<NativeAgentTaskStatusV1> {
    match place {
        ResolvedPlaceV1::Here(place) => {
            let status = crate::runs::start_local_turn(
                state,
                provider(agent)?,
                Path::new(&place.folder),
                text,
                new,
                &options(model, effort),
                conversation_id,
            )?;
            let _ = places::remember(&state.paths, &place.folder);
            Ok(status)
        }
        ResolvedPlaceV1::Shared {
            bridge_id,
            host_ref,
            scope,
        } => shared::turn(
            state,
            bridge_id,
            host_ref,
            scope,
            agent,
            text,
            new,
            options(model, effort),
            conversation_id,
        ),
    }
}

/// A session as it stands now.
pub(crate) enum ResolvedSessionV1 {
    Here(NativeSessionSnapshotV1),
    Shared {
        bridge_id: String,
        host_ref: String,
        scope_ref: String,
        snapshot: RemoteSnapshotV1,
    },
}

impl ResolvedSessionV1 {
    pub(crate) fn version(&self) -> String {
        match self {
            Self::Here(snapshot) => session_version(&snapshot.session),
            Self::Shared {
                bridge_id,
                host_ref,
                snapshot,
                ..
            } => shared::shared_session_version(bridge_id, host_ref, &snapshot.session),
        }
    }

    /// What it is as a Source, as the desk attaches it.
    fn source(&self, state: &AppState) -> SourceInputV1 {
        match self {
            Self::Here(snapshot) => SourceInputV1 {
                provider: snapshot.session.provider.to_owned(),
                session_id: snapshot.session.session_id.clone(),
                title: snapshot.session.title.clone().unwrap_or_default(),
                location: SourceLocationV1::Local {
                    folder: snapshot.session.workspace.clone(),
                },
            },
            Self::Shared {
                bridge_id,
                host_ref,
                scope_ref,
                snapshot,
            } => SourceInputV1 {
                provider: snapshot.session.provider.clone(),
                session_id: snapshot.session.session_id.clone(),
                title: snapshot.session.title.clone().unwrap_or_default(),
                location: SourceLocationV1::Remote {
                    room_id: bridge_id.clone(),
                    host_ref: host_ref.clone(),
                    device_label: shared::device_label(state, bridge_id, host_ref),
                    scope_ref: scope_ref.clone(),
                    folder_label: snapshot.session.workspace_label.clone(),
                },
            },
        }
    }
}

/// The session a phone named, read as the desk reads it.
pub(crate) fn session(state: &Arc<AppState>, named: &SessionRefV1) -> AppResult<ResolvedSessionV1> {
    provider(&named.agent)?;
    match &named.place {
        PlaceRefV1::Here { place_id } => {
            let (_, folder) = place_folder(state, place_id)?;
            let (claude, codex) = state.native_agents.lock().session_sources();
            Ok(ResolvedSessionV1::Here(sessions::inspect(
                &claude,
                &codex,
                &[folder],
                &named.agent,
                &named.session_id,
            )?))
        }
        PlaceRefV1::Shared {
            bridge_id,
            host_ref,
            scope_ref,
        } => Ok(ResolvedSessionV1::Shared {
            bridge_id: bridge_id.clone(),
            host_ref: host_ref.clone(),
            scope_ref: scope_ref.clone(),
            snapshot: shared::snapshot(
                state,
                bridge_id,
                host_ref,
                scope_ref,
                &named.agent,
                &named.session_id,
            )?,
        }),
    }
}

/// A session of another device as the desk shows it, with its lineage here.
pub(crate) fn shared_history(state: &AppState, resolved: &ResolvedSessionV1) -> Value {
    match resolved {
        ResolvedSessionV1::Shared {
            host_ref, snapshot, ..
        } => json!({
            "snapshot": snapshot,
            "lineage": state.sources.session_lineage(&snapshot.session.provider, &snapshot.session.session_id, Some(host_ref)),
            "stateVersion": resolved.version(),
        }),
        ResolvedSessionV1::Here(_) => Value::Null,
    }
}

/// Continues the session with the end the phone saw (its version was
/// checked against this snapshot): `continue_native_session` here, its
/// remote counterpart on another device, which checks it again.
pub(crate) fn continue_session(
    state: &Arc<AppState>,
    named: &SessionRefV1,
    resolved: &ResolvedSessionV1,
    text: &str,
    model: &Option<String>,
    effort: &Option<String>,
) -> AppResult<NativeAgentTaskStatusV1> {
    match (resolved, &named.place) {
        (ResolvedSessionV1::Here(snapshot), PlaceRefV1::Here { place_id }) => {
            let (place, _) = place_folder(state, place_id)?;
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
            .map_err(AppError::InvalidInput)
        }
        (
            ResolvedSessionV1::Shared {
                bridge_id,
                host_ref,
                scope_ref,
                snapshot,
            },
            _,
        ) => shared::continue_session(
            state,
            bridge_id,
            host_ref,
            scope_ref,
            snapshot,
            text,
            options(model, effort),
        ),
        _ => Err(AppError::InvalidInput(
            "That session is not where the phone named it.".into(),
        )),
    }
}

/// A conversation's grant key, its Sources and their version.
pub(crate) fn conversation(
    state: &AppState,
    conversation_id: &str,
) -> AppResult<(String, Vec<SourceV1>, String)> {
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

fn sources_answer(key: &str, sources: Vec<SourceV1>) -> Value {
    let version = sources_version(key, &sources);
    json!({ "sources": sources, "stateVersion": version })
}

/// `attach_conversation_source`: a session here or on another device (whose
/// share is checked again on every read).
pub(crate) fn attach(state: &Arc<AppState>, key: &str, source: &SessionRefV1) -> AppResult<Value> {
    let resolved = session(state, source)?;
    let sources = state
        .sources
        .attach(&state.paths, key, resolved.source(state))?;
    Ok(sources_answer(key, sources))
}

/// `detach_conversation_source`.
pub(crate) fn detach(state: &AppState, key: &str, source_id: Option<&str>) -> AppResult<Value> {
    let sources = state.sources.detach(key, source_id)?;
    Ok(sources_answer(key, sources))
}

/// `continue_session_with`: the new conversation runs in `place`, here or on
/// another device, named as the desk names it.
pub(crate) fn continue_with(
    state: &Arc<AppState>,
    key: &str,
    agent: &str,
    place: &PlaceRefV1,
    source: &SessionRefV1,
) -> AppResult<Value> {
    provider(agent)?;
    let (place, _) = self::place(state, place)?;
    let resolved = session(state, source)?;
    let sources = state.sources.continue_with(
        &state.paths,
        key,
        resolved.source(state),
        agent,
        &place.label(state),
    )?;
    Ok(sources_answer(key, sources))
}
