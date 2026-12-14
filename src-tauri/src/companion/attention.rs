//! The attention projection (docs/research/mobile-product-definition.md
//! §7.4): what on this Host needs its user now, derived from state the Host
//! already keeps, never a queue of its own. An item answered at the desk is
//! gone the next time it is read.
//!
//! Two kinds so far, the ones with a deadline or a blocked run:
//! - `request`: another device's request waiting for Accept (an executor
//!   Review, 15 minutes);
//! - `approval`: a local run waiting for a native approval.
//!
//! Each item carries the state version a Decide or Direct request must name.
//! Finished, failed and outcome-unknown runs join once the "seen" fact
//! exists, so an item leaves the list when opened on any device.

use serde::Serialize;

use super::dispatch::{review_version, task_version};
use crate::{host_runtime::HostRuntime as AppState, native_agent::NativeDecisionStateV1};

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) expires_at: Option<i64>,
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
    {
        let mut native = state.native_agents.lock();
        let mut reviews = native.invocation_reviews(now);
        reviews.sort_by(|a, b| a.expires_at.cmp(&b.expires_at).then_with(|| a.task_id.cmp(&b.task_id)));
        for review in reviews {
            items.push(AttentionItemV1 {
                id: format!("request:{}", review.task_id),
                kind: "request",
                task_id: review.task_id.clone(),
                agent: review.capability_display_name.clone(),
                place: review.shared_folder.clone(),
                from_host_ref: Some(review.peer_host_ref.clone()),
                expires_at: Some(review.expires_at),
                state_version: review_version(&review),
            });
        }
        let mut waiting: Vec<_> = runs
            .into_iter()
            .filter_map(|(task_id, place, agent)| {
                let status = native.task_status(&task_id).ok()?;
                status
                    .native_decisions
                    .iter()
                    .any(|decision| decision.state == NativeDecisionStateV1::Pending)
                    .then(|| AttentionItemV1 {
                        id: format!("approval:{task_id}"),
                        kind: "approval",
                        task_id,
                        agent,
                        place: Some(place),
                        from_host_ref: None,
                        expires_at: None,
                        state_version: task_version(&status),
                    })
            })
            .collect();
        waiting.sort_by(|a, b| a.task_id.cmp(&b.task_id));
        items.extend(waiting);
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"maris-companion-attention-v1\0");
    for item in &items {
        hasher.update(item.id.as_bytes());
        hasher.update(b"\0");
        hasher.update(item.state_version.as_bytes());
        hasher.update(b"\0");
    }
    AttentionV1 { version: format!("attention:{}", &hasher.finalize().to_hex()[..20]), items }
}
