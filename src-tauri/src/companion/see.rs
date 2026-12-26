//! What a Companion sees (§6.1): the Host's own reads, called as the desk
//! calls them, shaped for the phone. Read only: nothing here starts, changes
//! or approves anything.
//!
//! A read leaves out what would let the phone do more than it may: never a
//! pairing code, ticket or QR code (they would let anything pair), and never
//! a notification program's arguments (they may carry a token). The phone
//! names a folder only by a Place id the Host resolves (`crate::places`).

use std::path::PathBuf;

use serde_json::{json, Value};

use super::act::{place_version, session_version, sources_version};
use crate::{
    error::{AppError, AppResult},
    host_runtime::HostRuntime as AppState,
    native_agent::{
        sessions::{self, NativeSessionQueryV1, PROVIDER_CLAUDE_CODE, PROVIDER_CODEX},
        NativeAgentTaskStateV1, NativeAgentTaskStatusV1,
    },
    places::{self, PlaceV1},
    storage,
};

/// The Host's Places, most recently used first, each with the version a
/// turn sent there names.
pub(crate) fn places(state: &AppState) -> AppResult<Value> {
    let listed: Vec<Value> = places::list(&state.paths)?
        .into_iter()
        .map(|place| {
            let version = place_version(state, &place);
            let mut value = json!(place);
            value["stateVersion"] = json!(version);
            value
        })
        .collect();
    Ok(json!({ "places": listed }))
}

/// The Agents' sessions in one Place, or in every Place, newest activity
/// first, each with its Place id; and the runs still going: those the desk
/// started, those other devices asked this Host for (`hostedRuns`) and
/// those this Host asked other devices for (`remoteRuns`). A Place discovery
/// cannot look in is listed with why.
pub(crate) fn sessions(state: &AppState, place_id: Option<&str>) -> AppResult<Value> {
    let chosen = match place_id {
        Some(place_id) => vec![places::resolve(&state.paths, place_id)?],
        None => places::list(&state.paths)?,
    };
    let mut usable: Vec<(PlaceV1, PathBuf)> = Vec::new();
    let mut unavailable = Vec::new();
    for place in chosen {
        match sessions::authorized_workspaces(&state.paths, std::slice::from_ref(&place.folder)) {
            Ok(mut folders) => usable.push((place, folders.remove(0))),
            Err(error) => unavailable.push(
                json!({ "placeId": place.place_id, "name": place.name, "reason": error.message() }),
            ),
        }
    }
    let runs: Vec<Value> = state
        .runs
        .local_runs()
        .into_iter()
        .map(|(task_id, place, agent)| json!({ "taskId": task_id, "place": place, "agent": agent }))
        .collect();
    let remote_runs = remote_runs(state);
    let hosted_runs = hosted_runs(state);
    if usable.is_empty() {
        return Ok(
            json!({ "sessions": [], "unavailable": unavailable, "runs": runs, "hostedRuns": hosted_runs, "remoteRuns": remote_runs }),
        );
    }
    let folders: Vec<PathBuf> = usable.iter().map(|(_, folder)| folder.clone()).collect();
    let query = NativeSessionQueryV1 {
        workspaces: Vec::new(),
        provider: None,
        text: None,
        active_within_secs: None,
    };
    let (claude, codex) = state.native_agents.lock().session_sources();
    let discovery = sessions::discover(&claude, &codex, &folders, &query);
    let place_of = |workspace: &str| {
        let canonical = PathBuf::from(workspace).canonicalize().ok();
        usable
            .iter()
            .find(|(_, folder)| {
                folder.as_path() == std::path::Path::new(workspace)
                    || canonical.as_deref() == Some(folder.as_path())
            })
            .map(|(place, _)| place.place_id.clone())
    };
    let listed: Vec<Value> = discovery
        .sessions
        .iter()
        .map(|session| {
            json!({ "placeId": place_of(&session.workspace), "session": session, "stateVersion": session_version(session) })
        })
        .collect();
    Ok(json!({
        "observedAtMs": discovery.observed_at_ms,
        "providers": discovery.providers,
        "sessions": listed,
        "unavailable": unavailable,
        "runs": runs,
        "hostedRuns": hosted_runs,
        "remoteRuns": remote_runs,
    }))
}

/// The runs this Host asked other devices for that are still going: each
/// with its Bridge, that device and the task's version (Stop names it).
fn remote_runs(state: &AppState) -> Vec<Value> {
    let tasks = state.native_agents.lock().remote_tasks();
    going(state, tasks)
}

/// The runs other devices asked this Host for that are still going, in the
/// same form: here the device is the one that asked. This Host's user may
/// Stop them; only that device decides their approvals.
fn hosted_runs(state: &AppState) -> Vec<Value> {
    let tasks = state.native_agents.lock().hosted_tasks();
    going(state, tasks)
}

fn going(state: &AppState, tasks: Vec<(String, String, NativeAgentTaskStatusV1)>) -> Vec<Value> {
    tasks
        .into_iter()
        .filter(|(_, _, status)| {
            matches!(
                status.state,
                NativeAgentTaskStateV1::Queued | NativeAgentTaskStateV1::Running
            )
        })
        .map(|(bridge_id, host_ref, status)| {
            json!({
                "taskId": status.task_id,
                "bridgeId": bridge_id,
                "deviceName": super::shared::device_label(state, &bridge_id, &host_ref),
                "hostRef": host_ref,
                "place": status.workspace_name,
                "agentId": status.agent_id,
                "state": status.state,
                "stateVersion": super::dispatch::task_version(&status),
            })
        })
        .collect()
}

/// One session as the desk shows it: what it recorded lately (and whether
/// that is all of it), its status and evidence; the sessions it continues
/// and that continue it; and the Sources of conversations whose turns ran
/// in it here.
pub(crate) fn session_history(
    state: &AppState,
    place_id: &str,
    agent: &str,
    session_id: &str,
) -> AppResult<Value> {
    if agent != PROVIDER_CODEX && agent != PROVIDER_CLAUDE_CODE && agent != sessions::PROVIDER_DSH {
        return Err(AppError::InvalidInput(
            "Unknown native Agent provider.".into(),
        ));
    }
    let place = places::resolve(&state.paths, place_id)?;
    let folders =
        sessions::authorized_workspaces(&state.paths, std::slice::from_ref(&place.folder))?;
    let (claude, codex) = state.native_agents.lock().session_sources();
    let snapshot = sessions::inspect(&claude, &codex, &folders, agent, session_id)?;
    let sources: Vec<Value> = state
        .sources
        .session_sources(agent, session_id)
        .into_iter()
        .map(|(conversation_id, sources)| {
            let key = crate::sources::conversation_key(&conversation_id).unwrap_or_default();
            let version = sources_version(&key, &sources);
            json!({ "conversationId": conversation_id, "sources": sources, "stateVersion": version })
        })
        .collect();
    let version = session_version(&snapshot.session);
    Ok(json!({
        "placeId": place.place_id,
        "snapshot": snapshot,
        "stateVersion": version,
        "lineage": state.sources.session_lineage(agent, session_id, None),
        "conversations": sources,
    }))
}

/// Handoffs and workspace movements that need resolving, by Bridge, as the
/// desk's recovery card shows them.
pub(crate) fn movements(state: &AppState) -> AppResult<Value> {
    let native = state.native_agents.lock();
    let mut listed = Vec::new();
    for room in storage::list_rooms(&state.paths)? {
        let projection = native.recovery_projection_for_bridge(&room.id)?;
        let version = super::movement::recovery_version(&room.id, &projection);
        if let Some(projection) = projection {
            listed.push(
                json!({ "bridgeId": room.id, "projection": projection, "stateVersion": version }),
            );
        }
    }
    Ok(json!({ "movements": listed }))
}

/// Bridges and their devices, the folders this Host shares and their
/// switches, Full Access given and received, trusted devices, Companions,
/// and open Developer Terminals (who and until when, never their screen).
pub(crate) fn devices_and_permissions(state: &AppState) -> AppResult<Value> {
    let now = storage::now_ts();
    let master_key = {
        let config = state.config.read();
        crate::config::master_key(&config)?
    };
    let mut bridges = Vec::new();
    for room in storage::list_rooms(&state.paths)? {
        let info = storage::room_to_info_with_bridge_peers(&state.paths, room, &master_key)?;
        let terminals = state.developer_terminal.workspace(&info.id, now);
        let terminals: Vec<Value> = terminals
            .sessions
            .iter()
            .map(|session| {
                json!({
                    "role": session.role,
                    "state": session.state,
                    "targetHostRef": session.target_host_ref,
                    "environmentLabel": session.environment_label,
                    "expiresAt": session.expires_at,
                    "fullAccess": session.full_access,
                })
            })
            .collect();
        // Never the pairing or add-device code: it would let anything pair.
        bridges.push(json!({
            "bridgeId": info.id,
            "status": info.status,
            "pairingState": info.pairing_state,
            "createdAt": info.created_at,
            "expiresAt": info.expires_at,
            "peerDeviceName": info.peer_device_name,
            "peerConnected": info.peer_connected,
            "pairedDevices": info.paired_devices,
            "shares": crate::session_read_access::bridge_shares(&state.paths, &info.id, now)?,
            "fullAccess": crate::full_access::bridge_full_access(&state.paths, &info.id)?,
            "developerTerminals": terminals,
        }));
    }
    let companions = crate::companion::local::companions(state)?;
    Ok(json!({
        "bridges": bridges,
        "fullAccessGiven": crate::full_access::active_grants(&state.paths)?,
        "trustedDevices": crate::device_trust::trusted_devices(&state.paths)?,
        // Never the pairing card: only the phones and their grants.
        "companions": companions.phones,
    }))
}

/// How runs start here: the execution profile, Codex network folders,
/// Across the internet, notifications, and the Agents and models available.
pub(crate) fn configuration(state: &AppState) -> AppResult<Value> {
    let notifications = state.runs.notification_settings();
    let program = notifications
        .command
        .first()
        .map(|program| places::folder_name(program));
    let codex_network: Vec<Value> = state
        .runs
        .codex_network_folders()
        .into_iter()
        .map(|(folder, since)| json!({ "folder": folder, "since": since }))
        .collect();
    let (registry, (claude, codex)) = {
        let native = state.native_agents.lock();
        (native.capability_registry(), native.session_sources())
    };
    Ok(json!({
        "executionDefault": state.runs.execution_default(),
        "codexNetworkFolders": codex_network,
        "internet": crate::commands::internet_connectivity_view(state, None),
        "notifications": {
            "local": notifications.local,
            "includeDetails": notifications.include_details,
            // Its name only: its arguments may carry a token.
            "program": program,
        },
        "agents": registry.capabilities(),
        "models": crate::native_agent::model_catalog::read(&claude, &codex, None, false),
    }))
}
