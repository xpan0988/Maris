//! Work on another device, from the phone: a folder a device of one of this
//! Host's Bridges shares with it (a "shared place"), and that device's
//! sessions there. This Host asks that device exactly as the desk does
//! (`remote_native_session_query_for`, the remote turn and continue
//! commands); that device answers only within what it shares with this one,
//! and its own Review or Full Access admits any run. The phone names a
//! shared place by Bridge, device and share reference, never by path.
//!
//! Versions come from that device's answer: a shared place's covers the
//! share as it stands (what it allows, until when); a session's covers
//! where it ends and whether it can be continued.

use std::sync::Arc;

use serde_json::{json, Value};

use super::dispatch::{as_json, version};
use super::movement::wait;
use crate::{
    error::{AppError, AppResult},
    host_identity::HostRef,
    host_runtime::HostRuntime as AppState,
    native_agent::{
        sessions::{
            self,
            remote::{
                RemoteScopeV1, RemoteSessionOperationV1, RemoteSessionOutcomeV1,
                RemoteSessionQueryV1, RemoteSessionResponseV1, RemoteSessionV1, RemoteSnapshotV1,
            },
        },
        NativeAgentTaskStatusV1, NativeSessionOptionsV1,
    },
};

pub(crate) fn shared_place_version(
    bridge_id: &str,
    host_ref: &str,
    scope: &RemoteScopeV1,
) -> String {
    version("shared_place", &[bridge_id, host_ref, &as_json(scope)])
}

pub(crate) fn shared_session_version(
    bridge_id: &str,
    host_ref: &str,
    session: &RemoteSessionV1,
) -> String {
    version(
        "shared_session",
        &[
            bridge_id,
            host_ref,
            &session.provider,
            &session.session_id,
            &session.scope_ref,
            session.last_turn.marker.as_deref().unwrap_or(""),
            &as_json(&session.resume.verdict),
        ],
    )
}

/// One read-only query to that device, as the desk makes it; anything but a
/// plain answer is refused in that device's terms.
fn query(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
    operation: RemoteSessionOperationV1,
    provider: Option<&str>,
    session_id: Option<&str>,
) -> AppResult<RemoteSessionResponseV1> {
    answered(ask(
        state, bridge_id, host_ref, operation, provider, session_id,
    )?)
}

/// That device's answer as it gave it.
fn ask(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
    operation: RemoteSessionOperationV1,
    provider: Option<&str>,
    session_id: Option<&str>,
) -> AppResult<RemoteSessionResponseV1> {
    let query = RemoteSessionQueryV1 {
        schema_version: String::new(),
        request_id: String::new(),
        target_host_ref: String::new(),
        operation,
        provider: provider.map(str::to_owned),
        text: None,
        active_within_secs: None,
        scope_ref: None,
        session_id: session_id.map(str::to_owned),
        folder: None,
        refresh: None,
        tool: None,
        arguments: None,
        task_id: None,
    };
    wait(crate::commands::remote_native_session_query_for(
        state.clone(),
        bridge_id,
        host_ref,
        query,
    ))
}

/// A plain answer, or a refusal in that device's terms.
fn answered(response: RemoteSessionResponseV1) -> AppResult<RemoteSessionResponseV1> {
    let refused = |message: &str| Err(AppError::InvalidInput(message.into()));
    match response.outcome {
        RemoteSessionOutcomeV1::Ok => Ok(response),
        RemoteSessionOutcomeV1::NotAuthorized => {
            refused("That device does not share this with this computer now.")
        }
        RemoteSessionOutcomeV1::NotFound => refused("That device no longer has it."),
        RemoteSessionOutcomeV1::Busy => {
            refused("That device is still answering another question. Try again.")
        }
        RemoteSessionOutcomeV1::Unavailable => refused("That device cannot answer now."),
        RemoteSessionOutcomeV1::FolderRefused => {
            refused(response.detail.as_deref().unwrap_or("That device refused."))
        }
    }
}

/// The name this Host knows that device by, in that Bridge: the name the
/// desk shows for it.
pub(crate) fn device_label(state: &AppState, bridge_id: &str, host_ref: &str) -> String {
    crate::commands::paired_device_label(state, bridge_id, Some(host_ref))
}

/// What that device shares with this Host, and its sessions there, each
/// with the version a turn or a continuation names.
pub(crate) fn shared_with(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
) -> AppResult<Value> {
    let response = ask(
        state,
        bridge_id,
        host_ref,
        RemoteSessionOperationV1::Discover,
        None,
        None,
    )?;
    // A device that grants this Host nothing shares nothing with it: an
    // empty list, not a refusal.
    let response = match response.outcome {
        RemoteSessionOutcomeV1::NotAuthorized => RemoteSessionResponseV1 {
            scopes: Vec::new(),
            discovery: None,
            full_access: false,
            ..response
        },
        _ => answered(response)?,
    };
    let scopes: Vec<Value> = response
        .scopes
        .iter()
        .map(|scope| json!({ "scope": scope, "stateVersion": shared_place_version(bridge_id, host_ref, scope) }))
        .collect();
    let sessions: Vec<Value> = response
        .discovery
        .iter()
        .flat_map(|discovery| discovery.sessions.iter())
        .map(|session| json!({ "session": session, "stateVersion": shared_session_version(bridge_id, host_ref, session) }))
        .collect();
    Ok(json!({
        "bridgeId": bridge_id,
        "hostRef": host_ref,
        "deviceName": device_label(state, bridge_id, host_ref),
        "fullAccess": response.full_access,
        "scopes": scopes,
        "sessions": sessions,
    }))
}

/// One share as that device states it now.
pub(crate) fn scope(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
    scope_ref: &str,
) -> AppResult<RemoteScopeV1> {
    query(
        state,
        bridge_id,
        host_ref,
        RemoteSessionOperationV1::Workspaces,
        None,
        None,
    )?
    .scopes
    .into_iter()
    .find(|scope| scope.scope_ref == scope_ref)
    .ok_or_else(|| {
        AppError::NotFound("That device no longer shares that folder with this computer.".into())
    })
}

/// One of that device's sessions, only in the share the phone named.
pub(crate) fn snapshot(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
    scope_ref: &str,
    agent: &str,
    session_id: &str,
) -> AppResult<RemoteSnapshotV1> {
    if agent != sessions::PROVIDER_CODEX
        && agent != sessions::PROVIDER_CLAUDE_CODE
        && agent != sessions::PROVIDER_DSH
    {
        return Err(AppError::InvalidInput(
            "Unknown native Agent provider.".into(),
        ));
    }
    let snapshot = query(
        state,
        bridge_id,
        host_ref,
        RemoteSessionOperationV1::Inspect,
        Some(agent),
        Some(session_id),
    )?
    .snapshot
    .ok_or_else(|| AppError::NotFound("That device no longer has that session.".into()))?;
    if snapshot.session.scope_ref != scope_ref {
        return Err(AppError::NotFound(
            "That session is not in that folder.".into(),
        ));
    }
    Ok(snapshot)
}

/// The route of this Bridge's current session with that device, which the
/// desk's remote commands check they still use.
async fn route(state: &Arc<AppState>, bridge_id: &str, host_ref: &str) -> Result<String, String> {
    let target = HostRef::parse_peer(host_ref.to_owned(), &state.local_host_ref)
        .map_err(|error| error.message())?;
    let session = state
        .resolve_current_remote_host_session(bridge_id, &target)
        .await
        .map_err(|error| error.message())?;
    Ok(session.binding().peer_route_ref.clone())
}

/// A turn in a shared place: `start_remote_native_codex_task` or
/// `start_remote_native_claude_code_task`, as the desk sends them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn turn(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
    scope: &RemoteScopeV1,
    agent: &str,
    text: &str,
    new: bool,
    options: NativeSessionOptionsV1,
    conversation_id: Option<&str>,
) -> AppResult<NativeAgentTaskStatusV1> {
    let (bridge, host, text) = (bridge_id.to_owned(), host_ref.to_owned(), text.to_owned());
    let conversation = conversation_id.map(str::to_owned);
    match agent {
        sessions::PROVIDER_CODEX => wait(async {
            let peer = route(state, &bridge, &host).await?;
            crate::commands::start_remote_native_codex_task_for(
                state.clone(),
                bridge.clone(),
                peer,
                host.clone(),
                scope.scope_ref.clone(),
                text.clone(),
                !new,
                Some(scope.label.clone()),
                Some(options.clone()),
                conversation.clone(),
            )
            .await
        }),
        sessions::PROVIDER_CLAUDE_CODE | sessions::PROVIDER_DSH => wait(async {
            let peer = route(state, &bridge, &host).await?;
            crate::commands::start_remote_shared_turn(
                if agent == sessions::PROVIDER_DSH {
                    crate::runs::ProviderV1::Dsh
                } else {
                    crate::runs::ProviderV1::ClaudeCode
                },
                state.clone(),
                bridge.clone(),
                peer,
                host.clone(),
                scope.scope_ref.clone(),
                text.clone(),
                !new,
                Some(options.clone()),
                conversation.clone(),
            )
            .await
        }),
        _ => Err(AppError::InvalidInput(
            "Unknown native Agent provider.".into(),
        )),
    }
}

/// `continue_remote_native_session`, with the end the phone saw (its
/// version was checked against this snapshot); that device checks it again.
#[allow(clippy::too_many_arguments)]
pub(crate) fn continue_session(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
    scope_ref: &str,
    snapshot: &RemoteSnapshotV1,
    text: &str,
    options: NativeSessionOptionsV1,
) -> AppResult<NativeAgentTaskStatusV1> {
    let session = &snapshot.session;
    wait(async {
        let peer = route(state, bridge_id, host_ref).await?;
        crate::commands::continue_remote_native_session_for(
            state.clone(),
            bridge_id.to_owned(),
            peer,
            host_ref.to_owned(),
            session.provider.clone(),
            session.session_id.clone(),
            scope_ref.to_owned(),
            text.to_owned(),
            session.last_turn.marker.clone(),
            Some(options),
        )
        .await
    })
}

/// Stop for a run this Host asked another device for:
/// `cancel_remote_native_agent_task`, which tells that device.
pub(crate) fn stop(
    state: &Arc<AppState>,
    bridge_id: &str,
    host_ref: &str,
    task_id: &str,
) -> AppResult<NativeAgentTaskStatusV1> {
    wait(async {
        let peer = route(state, bridge_id, host_ref).await?;
        crate::commands::cancel_remote_native_agent_task_for(
            state.clone(),
            bridge_id.to_owned(),
            peer,
            host_ref.to_owned(),
            task_id.to_owned(),
        )
        .await
    })
}
