//! The attention projection (docs/research/mobile-product-definition.md
//! §7.4): what on this Host needs its user now, derived from state the Host
//! already keeps, never a queue of its own. An item answered at the desk is
//! gone the next time it is read.
//!
//! In order:
//! - `request`: another device's request waiting for Accept (an executor
//!   Review, 15 minutes);
//! - `approval`: a local run waiting for a native approval;
//! - `approval` also covers a run this Host asked another device for
//!   (`onHostRef`), whose Agent there waits for this Host's user.
//! - `finished`, `failed`, `unknown`: a run that ended and that no device
//!   has opened since, newest first: one this Host ran (with the commands it
//!   left running), or one it asked another device for (`onHostRef`). Opening it on the phone (`TaskStatus`) or reading it while
//!   Maris is in front marks it seen, and it leaves the list everywhere.
//!
//! Each item carries the state version a Decide, Act or Direct request must
//! name.

use serde::Serialize;

use super::dispatch::{review_version, task_version};
use crate::{
    host_runtime::HostRuntime as AppState,
    native_agent::{NativeAgentTaskStateV1, NativeDecisionStateV1},
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AttentionItemV1 {
    /// Stable across reads: the kind and the task.
    pub(crate) id: String,
    pub(crate) kind: &'static str,
    pub(crate) task_id: String,
    /// The Agent or capability, as this Host names it.
    pub(crate) agent: String,
    /// The folder's name, when the item has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) place: Option<String>,
    /// For a request: the Host that asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) from_host_ref: Option<String>,
    /// For a request: that device, as this Host names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) from_device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) expires_at: Option<i64>,
    /// For an ended run: when it ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ended_at: Option<i64>,
    /// For an ended run: commands it started that may still be running.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) leftover_commands: Option<usize>,
    /// For a run this Host asked another device for: that device.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) on_host_ref: Option<String>,
    pub(crate) state_version: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AttentionV1 {
    /// Moves whenever an item comes, goes or changes.
    pub(crate) version: String,
    pub(crate) items: Vec<AttentionItemV1>,
}

pub(crate) fn attention(state: &AppState, now: i64) -> AttentionV1 {
    let mut items = Vec::new();
    let runs = state.runs.local_runs();
    // Who asks is named once the Agents' lock is let go.
    let mut askers = Vec::new();
    {
        let mut native = state.native_agents.lock();
        let mut reviews = native.invocation_reviews(now);
        reviews.sort_by(|a, b| {
            a.expires_at
                .cmp(&b.expires_at)
                .then_with(|| a.task_id.cmp(&b.task_id))
        });
        for review in reviews {
            askers.push((
                items.len(),
                review.bridge_id.clone(),
                review.peer_host_ref.clone(),
            ));
            items.push(AttentionItemV1 {
                id: format!("request:{}", review.task_id),
                kind: "request",
                task_id: review.task_id.clone(),
                agent: review.capability_display_name.clone(),
                place: review.shared_folder.clone(),
                from_host_ref: Some(review.peer_host_ref.clone()),
                from_device: None,
                expires_at: Some(review.expires_at),
                ended_at: None,
                leftover_commands: None,
                on_host_ref: None,
                state_version: review_version(&review),
            });
        }
        let mut waiting: Vec<_> = runs
            .into_iter()
            .filter_map(|(task_id, place, agent)| {
                let status = native.task_status(&task_id).ok()?;
                let pending = status
                    .native_decisions
                    .iter()
                    .any(|decision| decision.state == NativeDecisionStateV1::Pending);
                let kind = if pending { "approval" } else { "waiting" };
                (status.state == NativeAgentTaskStateV1::Running
                    && (pending
                        || status.code.as_deref()
                            == Some(crate::native_agent::AWAITING_NATIVE_DECISION_CODE)))
                .then(|| AttentionItemV1 {
                    id: format!("{kind}:{task_id}"),
                    kind,
                    task_id,
                    agent,
                    place: Some(place),
                    from_host_ref: None,
                    from_device: None,
                    expires_at: None,
                    ended_at: None,
                    leftover_commands: None,
                    on_host_ref: None,
                    state_version: task_version(&status),
                })
            })
            .collect();
        // A run this Host asked another device for, whose Agent there waits
        // for this Host's user.
        waiting.extend(
            native
                .remote_tasks()
                .into_iter()
                .filter_map(|(_, host_ref, status)| {
                    let pending = status
                        .native_decisions
                        .iter()
                        .any(|decision| decision.state == NativeDecisionStateV1::Pending);
                    let kind = if pending { "approval" } else { "waiting" };
                    (status.state == NativeAgentTaskStateV1::Running
                        && (pending
                            || status.code.as_deref()
                                == Some(crate::native_agent::AWAITING_NATIVE_DECISION_CODE)))
                    .then(|| AttentionItemV1 {
                        id: format!("{kind}:{}", status.task_id),
                        kind,
                        task_id: status.task_id.clone(),
                        agent: crate::runs::family_name(&status.agent_id).to_owned(),
                        place: Some(status.workspace_name.clone()),
                        from_host_ref: None,
                        from_device: None,
                        expires_at: None,
                        ended_at: None,
                        leftover_commands: None,
                        on_host_ref: Some(host_ref),
                        state_version: task_version(&status),
                    })
                }),
        );
        waiting.sort_by(|a, b| a.task_id.cmp(&b.task_id));
        items.extend(waiting);
        // A run this Host no longer knows has nothing to open; it is left
        // out rather than shown without a version.
        items.extend(state.runs.unseen().into_iter().filter_map(|run| {
            let status = native.task_status(&run.task_id).ok()?;
            Some(AttentionItemV1 {
                id: format!("{}:{}", run.kind, run.task_id),
                kind: run.kind,
                task_id: run.task_id,
                agent: run.agent,
                place: Some(run.place),
                from_host_ref: None,
                from_device: None,
                expires_at: None,
                ended_at: Some(run.ended_at),
                leftover_commands: (run.leftover_commands > 0).then_some(run.leftover_commands),
                on_host_ref: run.host_ref,
                state_version: task_version(&status),
            })
        }));
    }
    for (index, bridge_id, host_ref) in askers {
        items[index].from_device = Some(super::shared::device_label(state, &bridge_id, &host_ref));
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"maris-companion-attention-v1\0");
    for item in &items {
        hasher.update(item.id.as_bytes());
        hasher.update(b"\0");
        hasher.update(item.state_version.as_bytes());
        hasher.update(b"\0");
    }
    AttentionV1 {
        version: format!("attention:{}", &hasher.finalize().to_hex()[..20]),
        items,
    }
}
