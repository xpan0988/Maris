//! Movements and their recovery from the phone (§6.1, Act and Direct):
//! sending a Place's folder to a device of a Bridge for Codex to run there,
//! approving that, asking what became of a task the other device ran, and
//! delivering a movement's result again. Each goes through the desk's own
//! command, which talks to the other device as it does for the desk; the
//! phone names the Bridge it saw, and the version it read is checked first:
//!
//! - a movement's version is its status (state, code, target, summary), so
//!   Approve applies only to the movement the phone showed;
//! - a Bridge's recovery version is its recovery card, so Reconcile and
//!   Retry act only on what the phone showed needed it.
//!
//! The desk's commands are async (they reach the other device); a Companion
//! call already runs on a blocking thread, which waits for them here.

use std::future::Future;
use std::sync::Arc;

use serde_json::{json, Value};

use super::dispatch::{as_json, version};
use crate::{
    error::{AppError, AppResult},
    host_identity::HostRef,
    host_runtime::HostRuntime as AppState,
    native_agent::{NativeAgentRecoveryProjectionV1, NativeAgentWorkspaceMovementV1},
};

pub(crate) fn movement_version(movement: &NativeAgentWorkspaceMovementV1) -> String {
    version("movement", &[&movement.movement_id, &as_json(movement)])
}

pub(crate) fn recovery_version(
    bridge_id: &str,
    projection: &Option<NativeAgentRecoveryProjectionV1>,
) -> String {
    version("recovery", &[bridge_id, &as_json(projection)])
}

/// Waits for one of the desk's async commands. Only from a Companion call,
/// which runs on the runtime's blocking pool.
pub(super) fn wait<T>(future: impl Future<Output = Result<T, String>>) -> AppResult<T> {
    let handle = tokio::runtime::Handle::try_current()
        .map_err(|_| AppError::InvalidInput("This computer could not answer. Try again.".into()))?;
    handle.block_on(future).map_err(AppError::InvalidInput)
}

/// A Bridge's recovery card and its version.
pub(crate) fn recovery(
    state: &AppState,
    bridge_id: &str,
) -> AppResult<(Option<NativeAgentRecoveryProjectionV1>, String)> {
    crate::storage::get_room_by_id(&state.paths, bridge_id)?;
    let projection = state
        .native_agents
        .lock()
        .recovery_projection_for_bridge(bridge_id)?;
    let version = recovery_version(bridge_id, &projection);
    Ok((projection, version))
}

fn movement_answer(movement: NativeAgentWorkspaceMovementV1) -> Value {
    let version = movement_version(&movement);
    json!({ "movement": movement, "stateVersion": version })
}

/// `propose_remote_native_codex_workspace_movement`: the Place's folder, to
/// `target` on `bridge_id`. Nothing moves until it is approved.
pub(crate) fn propose(
    state: &Arc<AppState>,
    folder: &str,
    bridge_id: &str,
    target_host_ref: &str,
    task: &str,
    conversation_id: Option<&str>,
) -> AppResult<Value> {
    let movement = wait(
        crate::commands::propose_remote_native_codex_workspace_movement_for(
            state.clone(),
            target_host_ref.to_owned(),
            folder.to_owned(),
            task.to_owned(),
            bridge_id.to_owned(),
            conversation_id.map(str::to_owned),
        ),
    )?;
    Ok(movement_answer(movement))
}

/// The movement as it stands, with its version.
pub(crate) fn movement(
    state: &AppState,
    movement_id: &str,
) -> AppResult<(NativeAgentWorkspaceMovementV1, String)> {
    let movement = state.native_agents.lock().movement_status(movement_id)?;
    let version = movement_version(&movement);
    Ok((movement, version))
}

/// `approve_remote_native_codex_workspace_movement`, over the Bridge's
/// current session with the target (the desk passes the one it shows).
pub(crate) fn approve(
    state: &Arc<AppState>,
    bridge_id: &str,
    movement: &NativeAgentWorkspaceMovementV1,
) -> AppResult<Value> {
    let target = HostRef::parse_peer(movement.target_host_ref.clone(), &state.local_host_ref)?;
    let approved = wait(async {
        let session = state
            .resolve_current_remote_host_session(bridge_id, &target)
            .await
            .map_err(|error| error.message())?;
        let peer = session.binding().peer_route_ref.clone();
        crate::commands::approve_remote_native_codex_workspace_movement_for(
            state.clone(),
            movement.movement_id.clone(),
            bridge_id.to_owned(),
            peer,
        )
        .await
    })?;
    Ok(movement_answer(approved))
}

/// `reconcile_remote_native_agent_task`, for the task on the Bridge's
/// recovery card: a query to the device that ran it.
pub(crate) fn reconcile(
    state: &Arc<AppState>,
    bridge_id: &str,
    projection: &NativeAgentRecoveryProjectionV1,
) -> AppResult<Value> {
    let target = projection.target_host_ref.clone().ok_or_else(|| {
        AppError::InvalidInput(
            "That task ran on this computer: there is no other device to ask.".into(),
        )
    })?;
    let receipt = wait(crate::commands::reconcile_remote_native_agent_task_for(
        state.clone(),
        bridge_id.to_owned(),
        target,
        projection.task.task_id.clone(),
        projection
            .movement
            .as_ref()
            .map(|movement| movement.movement_id.clone()),
    ))?;
    Ok(json!({ "asked": receipt }))
}

/// `retry_native_agent_workspace_result_return`: the result is delivered
/// again; the Agent does not run.
pub(crate) fn retry_return(
    state: &Arc<AppState>,
    bridge_id: &str,
    movement_id: &str,
) -> AppResult<Value> {
    let movement = wait(
        crate::commands::retry_native_agent_workspace_result_return_for(
            state.clone(),
            movement_id.to_owned(),
            bridge_id.to_owned(),
        ),
    )?;
    Ok(movement_answer(movement))
}
