//! A collaboration's communication and execution, measured from its Journal
//! alone (E3 of the in-flight study; the architecture review's item 6): what
//! every run used to be measured by hand from native traces.
//!
//! Counts and times only: no message text, command, path, value or output.
//! Times are seconds. Facts Maris did not observe (a turn that started while
//! it was not running) are left out of the timings, never estimated.

use serde::Serialize;

use super::{BasisV1, CollaborationV1, EntryBodyV1, StatusV1, PASTEY_ALIAS, USER_ALIAS};

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemberMetricsV1 {
    pub(crate) alias: String,
    pub(crate) turns: u32,
    pub(crate) automatic_turns: u32,
    pub(crate) completed_turns: u32,
    /// Seconds in turns whose start Maris saw.
    pub(crate) turn_seconds: i64,
    pub(crate) actions: u32,
    pub(crate) commands: u32,
    pub(crate) failed_commands: u32,
    /// Actions its harness refused for want of an approval.
    pub(crate) denied: u32,
    /// Files its harness reported editing (a command that writes a file
    /// is not among them).
    pub(crate) files_changed: u32,
    /// Paths Maris's own scans found changed between its turns' start and
    /// end, however they changed.
    pub(crate) files_observed: u32,
    /// Acts its turns carried by each binding (before the per-turn rules).
    pub(crate) acts_by_blocks: u32,
    pub(crate) acts_by_tools: u32,
    pub(crate) messages_sent: u32,
    pub(crate) summaries: u32,
}

/// The middle and the largest of some durations (seconds).
#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DurationsV1 {
    pub(crate) count: u32,
    pub(crate) median: Option<i64>,
    pub(crate) max: Option<i64>,
}

impl DurationsV1 {
    fn of(mut values: Vec<i64>) -> Self {
        values.sort_unstable();
        Self {
            count: values.len() as u32,
            median: (!values.is_empty()).then(|| values[values.len() / 2]),
            max: values.last().copied(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MessageMetricsV1 {
    /// Messages members wrote to each other.
    pub(crate) between_members: u32,
    pub(crate) to_user: u32,
    pub(crate) from_user: u32,
    pub(crate) from_maris: u32,
    pub(crate) delivered: u32,
    /// Waiting for approval, or approved and not yet delivered.
    pub(crate) pending: u32,
    pub(crate) undeliverable: u32,
    /// From a member's message being published to the start of the turn
    /// that delivered it: approval, a busy recipient and scheduling.
    pub(crate) delivery_seconds: DurationsV1,
    pub(crate) deepest_hop: u8,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActMetricsV1 {
    pub(crate) summaries: u32,
    pub(crate) waits: u32,
    pub(crate) plan_proposals: u32,
    pub(crate) plan_acceptances: u32,
    pub(crate) progress_reports: u32,
    /// Blocks or acts Maris did not take, as told to the user (a refused
    /// attestation is counted under `attestations_not_matched` only).
    pub(crate) refused: u32,
    pub(crate) attestations_matched: u32,
    pub(crate) attestations_not_matched: u32,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndependenceMetricV1 {
    pub(crate) task: String,
    pub(crate) of: String,
    /// The two files' SHA-256 agreed (absent: no two digests to compare).
    pub(crate) agreed: Option<bool>,
    /// Messages the original's owner delivered to it while it was open.
    pub(crate) contact: u32,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeliverableMetricsV1 {
    /// Deliverables Maris found: a commit in the author's repository or a
    /// file it hashed.
    pub(crate) verified: u32,
    /// Tasks reported done whose deliverable Maris could not find.
    pub(crate) unverified: u32,
    /// Distinct file digests that more than one member delivered (reuse or
    /// agreement: the same bytes reached twice).
    pub(crate) shared_digests: u32,
    pub(crate) independence: Vec<IndependenceMetricV1>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CollaborationMetricsV1 {
    pub(crate) members: Vec<MemberMetricsV1>,
    pub(crate) messages: MessageMetricsV1,
    pub(crate) acts: ActMetricsV1,
    pub(crate) deliverables: DeliverableMetricsV1,
    /// From the first entry to the last (seconds).
    pub(crate) span_seconds: i64,
}

fn digest_of(line: &str) -> Option<&str> {
    line.split("SHA-256 ").nth(1).and_then(|rest| rest.split_whitespace().next())
}

pub(crate) fn metrics(item: &CollaborationV1) -> CollaborationMetricsV1 {
    let mut out = CollaborationMetricsV1 {
        members: item
            .record
            .members
            .iter()
            .map(|member| MemberMetricsV1 { alias: member.alias.clone(), ..MemberMetricsV1::default() })
            .collect(),
        ..CollaborationMetricsV1::default()
    };
    let starts: std::collections::HashMap<&str, i64> = item
        .entries
        .iter()
        .filter_map(|entry| match &entry.body {
            EntryBodyV1::Turn { task_id, started_at: Some(started), .. } => Some((task_id.as_str(), *started)),
            _ => None,
        })
        .collect();
    let mut delivery = Vec::new();
    let mut digests: std::collections::HashMap<String, std::collections::HashSet<String>> = std::collections::HashMap::new();
    for entry in &item.entries {
        let member = entry.member.as_deref().and_then(|alias| out.members.iter().position(|member| member.alias == alias));
        match &entry.body {
            EntryBodyV1::Turn { state, automatic, activity, started_at, acts, files, .. } => {
                if let Some(index) = member {
                    let row = &mut out.members[index];
                    row.turns += 1;
                    row.automatic_turns += u32::from(*automatic);
                    row.completed_turns += u32::from(*state == crate::native_agent::NativeAgentTaskStateV1::Completed);
                    if let Some(started) = started_at {
                        row.turn_seconds += (entry.at - started).max(0);
                    }
                    if let Some(activity) = activity {
                        row.actions += activity.actions;
                        row.commands += activity.commands;
                        row.failed_commands += activity.failed_commands;
                        row.denied += activity.denied;
                        row.files_changed += activity.files_changed;
                    }
                    if let Some(super::manifest::FileStateV1::Observed { changes }) = files {
                        row.files_observed += changes.total;
                    }
                    if let Some(acts) = acts {
                        row.acts_by_blocks += acts.blocks;
                        row.acts_by_tools += acts.tools;
                    }
                }
            }
            EntryBodyV1::Message { from, to, hop, .. } => {
                match (from.as_str(), to.as_str()) {
                    (PASTEY_ALIAS, _) => out.messages.from_maris += 1,
                    (USER_ALIAS, _) => out.messages.from_user += 1,
                    (_, USER_ALIAS) => out.messages.to_user += 1,
                    _ => out.messages.between_members += 1,
                }
                if from != PASTEY_ALIAS && from != USER_ALIAS {
                    if let Some(index) = member {
                        out.members[index].messages_sent += 1;
                    }
                    out.messages.deepest_hop = out.messages.deepest_hop.max(*hop);
                }
                match &entry.status {
                    Some(StatusV1::Included { task_id }) => {
                        out.messages.delivered += 1;
                        let from_member = from != PASTEY_ALIAS && from != USER_ALIAS;
                        if let (true, Some(started)) = (from_member, starts.get(task_id.as_str())) {
                            delivery.push((started - entry.at).max(0));
                        }
                    }
                    Some(StatusV1::Undeliverable { .. }) => out.messages.undeliverable += 1,
                    Some(StatusV1::Waiting | StatusV1::Approved { .. } | StatusV1::Auto { .. } | StatusV1::Scheduled { .. }) => {
                        out.messages.pending += 1
                    }
                    _ => {}
                }
            }
            EntryBodyV1::Summary { .. } => {
                out.acts.summaries += 1;
                if let Some(index) = member {
                    out.members[index].summaries += 1;
                }
            }
            EntryBodyV1::Wait { .. } => out.acts.waits += 1,
            EntryBodyV1::PlanProposed { .. } => out.acts.plan_proposals += 1,
            EntryBodyV1::PlanAccepted { .. } => out.acts.plan_acceptances += 1,
            EntryBodyV1::PlanProgress { verified, .. } => {
                out.acts.progress_reports += 1;
                for line in verified {
                    if line.contains(": independent of ") {
                        let (task, rest) = line.trim_start_matches("task ").split_once(": independent of ").unwrap_or(("", ""));
                        let of = rest.split(':').next().unwrap_or("").to_owned();
                        let agreed = if line.contains("the same SHA-256") {
                            Some(true)
                        } else if line.contains("SHA-256 differs") {
                            Some(false)
                        } else {
                            None
                        };
                        let contact = line
                            .split(" received ")
                            .nth(1)
                            .and_then(|rest| rest.split_whitespace().next())
                            .and_then(|count| count.parse().ok())
                            .unwrap_or(0);
                        // A later record of the same pair (made when the
                        // original finished second) supersedes the first.
                        out.deliverables.independence.retain(|known| !(known.task == task && known.of == of));
                        out.deliverables.independence.push(IndependenceMetricV1 { task: task.to_owned(), of, agreed, contact });
                    } else if line.contains(" exists in its repository") || line.contains(" has SHA-256 ") {
                        out.deliverables.verified += 1;
                        if let (Some(digest), Some(author)) = (digest_of(line), entry.member.as_deref()) {
                            digests.entry(digest.to_owned()).or_default().insert(author.to_owned());
                        }
                    }
                }
            }
            EntryBodyV1::Attention { text } if entry.basis == BasisV1::Fact => {
                if text.starts_with("Maris did not take ") && !text.starts_with("Maris did not take an attestation ") {
                    out.acts.refused += 1;
                }
                if text.contains("but its deliverable is unverified") {
                    out.deliverables.unverified += 1;
                }
            }
            EntryBodyV1::Attested { matched, .. } => {
                if *matched {
                    out.acts.attestations_matched += 1;
                } else {
                    out.acts.attestations_not_matched += 1;
                }
            }
            _ => {}
        }
    }
    out.messages.delivery_seconds = DurationsV1::of(delivery);
    out.deliverables.shared_digests = digests.values().filter(|authors| authors.len() > 1).count() as u32;
    out.span_seconds = match (item.entries.first(), item.entries.last()) {
        (Some(first), Some(last)) => (last.at - first.at).max(0),
        _ => 0,
    };
    out
}
