//! What an authorised Companion request does: the existing command it
//! names, called the way the desktop calls it (§7.1). Nothing here decides
//! authority (`CompanionService::authorize` did) or bypasses a command's own
//! checks (each still re-validates its state).
//!
//! **State versions.** Every Decide, Act and Direct request names the state
//! version of the object it was taken against, as the phone read it (task
//! status, a Review, a Place, a session, a conversation's Sources). The
//! version covers what the user decided on: a task's lifecycle and its
//! pending native requests; a Review's binding and expiry; the others are in
//! `act`.
//! If it moved, the request is refused and the phone reads again, so an
//! answer is never applied to something the user did not see. Output a task
//! streams does not move its version: stopping a running task stays possible.

use std::sync::Arc;

use serde_json::{json, Value};

use maris_companion::{CompanionCommandV1, NativeDecisionV1 as CompanionDecisionV1, PlaceRefV1};

use super::{act, movement, AuthorizedRequestV1, CompanionRefusalV1};
use crate::{
    error::AppError,
    host_runtime::HostRuntime as AppState,
    native_agent::{
        NativeAgentDecisionV1, NativeAgentTaskStatusV1, NativeDecisionV1, NativeInvocationReviewV1,
        NATIVE_AGENT_PROTOCOL_SCHEMA,
    },
    storage,
};

const VERSION_DOMAIN: &[u8] = b"maris-companion-state-version-v1\0";

pub(super) fn version(kind: &str, fields: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(VERSION_DOMAIN);
    for field in std::iter::once(kind).chain(fields.iter().copied()) {
        hasher.update(&(field.len() as u64).to_be_bytes());
        hasher.update(field.as_bytes());
    }
    format!("{kind}:{}", &hasher.finalize().to_hex()[..20])
}

pub(super) fn as_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// A task's version: its lifecycle and the native requests it waits on.
pub(crate) fn task_version(status: &NativeAgentTaskStatusV1) -> String {
    let mut fields = vec![status.task_id.clone(), as_json(&status.state)];
    for review in &status.native_decisions {
        fields.extend([
            review.review_ref.clone(),
            as_json(&review.state),
            review.content_digest.clone(),
        ]);
    }
    version(
        "task",
        &fields.iter().map(String::as_str).collect::<Vec<_>>(),
    )
}

/// A Review's version: who asks, on which session, until when.
pub(crate) fn review_version(review: &NativeInvocationReviewV1) -> String {
    version(
        "review",
        &[
            &review.task_id,
            &review.bridge_id,
            &review.peer_host_ref,
            &review.requesting_peer_session_id,
            &review.expires_at.to_string(),
        ],
    )
}

fn refused(error: AppError) -> CompanionRefusalV1 {
    CompanionRefusalV1 {
        code: "companion_command_refused",
        message: error.message(),
    }
}

fn moved() -> CompanionRefusalV1 {
    CompanionRefusalV1 {
        code: "companion_state_moved",
        message: "This changed since the phone showed it. Look again before you answer.".into(),
    }
}

fn expect(request: &AuthorizedRequestV1, current: &str) -> Result<(), CompanionRefusalV1> {
    match request.state_version.as_deref() {
        None => Err(CompanionRefusalV1 {
            code: "companion_state_version_required",
            message: "The phone must say which state it acted on.".into(),
        }),
        Some(seen) if seen == current => Ok(()),
        Some(_) => Err(moved()),
    }
}

fn task_answer(status: NativeAgentTaskStatusV1) -> Value {
    let state_version = task_version(&status);
    json!({ "status": status, "stateVersion": state_version })
}

fn pending_review(
    state: &AppState,
    review_id: &str,
    now: i64,
) -> Result<NativeInvocationReviewV1, CompanionRefusalV1> {
    state
        .native_agents
        .lock()
        .invocation_reviews(now)
        .into_iter()
        .find(|review| review.task_id == review_id)
        .ok_or_else(moved)
}

/// Runs an authorised request as the existing command it names. Commands not
/// wired yet are refused plainly; none is answered by guessing.
pub(crate) fn dispatch(
    state: &Arc<AppState>,
    request: AuthorizedRequestV1,
) -> Result<Value, CompanionRefusalV1> {
    let now = storage::now_ts();
    match &request.command {
        CompanionCommandV1::HostStatus => Ok(json!({
            "hostRef": state.local_host_ref.as_str(),
            "deviceName": crate::transfer::device_name(),
            "version": env!("CARGO_PKG_VERSION"),
        })),
        CompanionCommandV1::Attention => Ok(json!(super::attention::attention(state, now))),
        CompanionCommandV1::ListPlaces => super::see::places(state).map_err(refused),
        CompanionCommandV1::ListSessions { place_id } => {
            super::see::sessions(state, place_id.as_deref()).map_err(refused)
        }
        CompanionCommandV1::SharedWith {
            bridge_id,
            host_ref,
        } => super::shared::shared_with(state, bridge_id, host_ref).map_err(refused),
        CompanionCommandV1::SessionHistory { session } => match &session.place {
            PlaceRefV1::Here { place_id } => {
                super::see::session_history(state, place_id, &session.agent, &session.session_id)
                    .map_err(refused)
            }
            PlaceRefV1::Shared { .. } => {
                let resolved = act::session(state, session).map_err(refused)?;
                Ok(act::shared_history(state, &resolved))
            }
        },
        CompanionCommandV1::ConversationSources { conversation_id } => {
            super::act::conversation_sources(state, conversation_id).map_err(refused)
        }
        CompanionCommandV1::ListMovements => super::see::movements(state).map_err(refused),
        CompanionCommandV1::DevicesAndPermissions => {
            super::see::devices_and_permissions(state).map_err(refused)
        }
        CompanionCommandV1::HostConfiguration => super::see::configuration(state).map_err(refused),
        // get_native_agent_task_status. Opening an ended run marks it seen.
        CompanionCommandV1::TaskStatus { task_id } => {
            let status = state
                .native_agents
                .lock()
                .task_status(task_id)
                .map_err(refused)?;
            state.runs.seen(task_id);
            let mut answer = task_answer(status);
            let native = state.native_agents.lock();
            if let Some((movement, applied)) = native.task_handoff(task_id) {
                answer["handoff"] = json!({
                    "state": movement.state,
                    "appliedHere": applied,
                    "retryRequired": movement.code.as_deref() == Some("result_return_retry_required"),
                });
            }
            if let Some(session) = native.local_task_native_session(task_id) {
                answer["localSession"] =
                    json!({"provider": session.provider, "sessionId": session.session_id});
            }
            Ok(answer)
        }
        // respond_local_native_decision: a task this Host's user started here.
        CompanionCommandV1::DecideNative {
            task_id,
            review_ref,
            content_digest,
            decision,
        } => {
            let mut native = state.native_agents.lock();
            expect(
                &request,
                &task_version(&native.task_status(task_id).map_err(refused)?),
            )?;
            // respond_remote_native_decision, for a run this Host asked
            // another device for: that device checks it again before its
            // Agent sees it. Delivery is not application; the task's status
            // tells what happened.
            if let Some((bridge_id, _, _)) = native.remote_task(task_id) {
                drop(native);
                let decision = match decision {
                    CompanionDecisionV1::ApproveOnce => NativeDecisionV1::Accept,
                    CompanionDecisionV1::Deny => NativeDecisionV1::Decline,
                };
                super::movement::wait(crate::commands::respond_remote_native_decision_for(
                    state.clone(),
                    bridge_id,
                    task_id.clone(),
                    review_ref.clone(),
                    content_digest.clone(),
                    decision,
                ))
                .map_err(refused)?;
                return state
                    .native_agents
                    .lock()
                    .task_status(task_id)
                    .map(task_answer)
                    .map_err(refused);
            }
            let decision = NativeAgentDecisionV1 {
                schema_version: NATIVE_AGENT_PROTOCOL_SCHEMA.into(),
                decision_id: uuid::Uuid::new_v4().to_string(),
                task_id: task_id.clone(),
                target_host_ref: state.local_host_ref.as_str().into(),
                review_ref: review_ref.clone(),
                content_digest: content_digest.clone(),
                decision: match decision {
                    CompanionDecisionV1::ApproveOnce => NativeDecisionV1::Accept,
                    CompanionDecisionV1::Deny => NativeDecisionV1::Decline,
                },
            };
            native
                .submit_local_native_decision(&decision, now)
                .map(task_answer)
                .map_err(refused)
        }
        // cancel_native_agent_task, or cancel_remote_native_agent_task for a
        // run this Host asked another device for.
        CompanionCommandV1::Stop { task_id } => {
            let (bridge_id, host_ref) = {
                let mut native = state.native_agents.lock();
                expect(
                    &request,
                    &task_version(&native.task_status(task_id).map_err(refused)?),
                )?;
                match native.remote_task(task_id) {
                    Some((bridge_id, host_ref, _)) => (bridge_id, host_ref),
                    None => {
                        return native
                            .cancel_task(task_id)
                            .map(task_answer)
                            .map_err(refused)
                    }
                }
            };
            super::shared::stop(state, &bridge_id, &host_ref, task_id)
                .map(task_answer)
                .map_err(refused)
        }
        // deny_native_invocation_review
        CompanionCommandV1::DenyRequest { review_id } => {
            expect(
                &request,
                &review_version(&pending_review(state, review_id, now)?),
            )?;
            state
                .native_agents
                .lock()
                .deny_invocation_review(review_id, now)
                .map(task_answer)
                .map_err(refused)
        }
        // accept_native_invocation_review: the Review's exact session,
        // Bridge, ownership, capability and share are checked again there.
        CompanionCommandV1::AcceptRequest { review_id } => {
            expect(
                &request,
                &review_version(&pending_review(state, review_id, now)?),
            )?;
            crate::commands::accept_native_invocation_review_for(state, review_id)
                .map(task_answer)
                .map_err(refused)
        }
        // start_native_codex_task / start_native_claude_code_task, or their
        // remote counterparts in a folder another device shares.
        CompanionCommandV1::SendTurn {
            place,
            agent,
            text,
            model,
            effort,
            conversation_id,
        }
        | CompanionCommandV1::NewConversation {
            place,
            agent,
            text,
            model,
            effort,
            conversation_id,
        } => {
            let new = matches!(request.command, CompanionCommandV1::NewConversation { .. });
            let (place, current) = act::place(state, place).map_err(refused)?;
            expect(&request, &current)?;
            act::turn(
                state,
                &place,
                agent,
                text,
                new,
                model,
                effort,
                conversation_id.as_deref(),
            )
            .map(task_answer)
            .map_err(refused)
        }
        // continue_native_session (or continue_remote_native_session), only
        // while the session ends where the phone saw it.
        CompanionCommandV1::ContinueSession {
            session,
            text,
            model,
            effort,
        } => {
            let resolved = act::session(state, session).map_err(refused)?;
            expect(&request, &resolved.version())?;
            act::continue_session(state, session, &resolved, text, model, effort)
                .map(task_answer)
                .map_err(refused)
        }
        // attach_conversation_source / detach_conversation_source /
        // continue_session_with.
        CompanionCommandV1::AttachSource {
            conversation_id, ..
        }
        | CompanionCommandV1::DetachSource {
            conversation_id, ..
        }
        | CompanionCommandV1::ContinueWith {
            conversation_id, ..
        } => {
            let (key, _, current) = act::conversation(state, conversation_id).map_err(refused)?;
            expect(&request, &current)?;
            match &request.command {
                CompanionCommandV1::AttachSource { source, .. } => act::attach(state, &key, source),
                CompanionCommandV1::DetachSource { source_id, .. } => {
                    act::detach(state, &key, source_id.as_deref())
                }
                CompanionCommandV1::ContinueWith {
                    agent,
                    place,
                    source,
                    ..
                } => act::continue_with(state, &key, agent, place, source),
                _ => unreachable!("matched above"),
            }
            .map_err(refused)
        }
        // The phone gives up its own grant (revoke_companion, for itself).
        CompanionCommandV1::SetPush { push } => {
            super::push::set(state, &request.grant_id, push.as_ref()).map_err(refused)
        }
        CompanionCommandV1::GiveUpGrant => {
            state
                .companion
                .lock()
                .revoke(&state.paths, &request.grant_id, now)?;
            Ok(json!({ "givenUp": true }))
        }
        // propose_remote_native_codex_workspace_movement, from a Place.
        CompanionCommandV1::ProposeMovement {
            place_id,
            bridge_id,
            target_host_ref,
            task,
            conversation_id,
        } => {
            let place = crate::places::resolve(&state.paths, place_id).map_err(refused)?;
            expect(&request, &act::place_version(state, &place))?;
            movement::propose(
                state,
                &place.folder,
                bridge_id,
                target_host_ref,
                task,
                conversation_id.as_deref(),
            )
            .map_err(refused)
        }
        // approve_remote_native_codex_workspace_movement.
        CompanionCommandV1::ApproveMovement {
            bridge_id,
            movement_id,
        } => {
            let (current, version) = movement::movement(state, movement_id).map_err(refused)?;
            expect(&request, &version)?;
            movement::approve(state, bridge_id, &current).map_err(refused)
        }
        // reconcile_remote_native_agent_task / retry_native_agent_workspace_result_return,
        // for what the Bridge's recovery card shows.
        CompanionCommandV1::Reconcile { bridge_id, .. }
        | CompanionCommandV1::RetryReturn { bridge_id, .. } => {
            let (projection, version) = movement::recovery(state, bridge_id).map_err(refused)?;
            expect(&request, &version)?;
            let nothing = || CompanionRefusalV1 {
                code: "companion_state_moved",
                message: "That needs nothing now. Look again.".into(),
            };
            match &request.command {
                CompanionCommandV1::Reconcile { task_id, .. } => {
                    let projection = projection
                        .filter(|projection| &projection.task.task_id == task_id)
                        .ok_or_else(nothing)?;
                    movement::reconcile(state, bridge_id, &projection)
                }
                CompanionCommandV1::RetryReturn { movement_id, .. } => {
                    projection
                        .and_then(|projection| projection.movement)
                        .filter(|movement| &movement.movement_id == movement_id)
                        .ok_or_else(nothing)?;
                    movement::retry_return(state, bridge_id, movement_id)
                }
                _ => unreachable!("matched above"),
            }
            .map_err(refused)
        }
        // Sharing on the link (`items`).
        CompanionCommandV1::ListShared => {
            super::items::list(state, &request.phone_host_ref).map_err(refused)
        }
        CompanionCommandV1::FetchShared { item_id } => super::items::fetch(
            state,
            &request.session_pair,
            &request.phone_host_ref,
            item_id,
        )
        .map_err(refused),
        CompanionCommandV1::ShareText {
            text,
            copy_to_clipboard,
        } => super::items::share_text(state, &request.phone_host_ref, text, *copy_to_clipboard)
            .map_err(refused),
        // Files land only whole; an image asked for also goes on this
        // computer's clipboard then.
        CompanionCommandV1::ShareFile {
            name,
            mime_type,
            size,
            blake3,
            copy_to_clipboard,
        } => super::items::announce(
            state,
            &request.session_pair,
            &request.phone_host_ref,
            name,
            mime_type,
            *size,
            blake3,
            *copy_to_clipboard,
        )
        .map_err(refused),
    }
}

#[cfg(test)]
mod tests;
