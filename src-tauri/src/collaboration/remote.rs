//! M4 sends each Host's Journal entries directly over the Collaboration's
//! Bridge. The convener assigns aliases to Hosts. The receiving Host
//! authenticates each author against its own pin and admits its own turns.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    canonical_workspace, invalid, now, valid_alias, BasisV1, CollaborationRecordV1,
    CollaborationServiceV1, CollaborationStateV1, CollaborationV1, EntryBodyV1, EntryV1,
    GrantEndV1, MemberChangeV1, MemberV1, ProviderV1, StatusV1, UserActionV1, MAX_GOAL_CHARS,
    MAX_MEMBERS, MAX_NAME_CHARS, MAX_ROLE_CHARS, SCHEMA_VERSION, USER_ALIAS,
};
use crate::error::{AppError, AppResult};
use crate::native_agent::MAX_MESSAGE_BODY_BYTES;

pub(crate) const COLLAB_MEMBER_KIND: &str = "native_agent.collab_member";
pub(crate) const COLLAB_ENTRIES_KIND: &str = "native_agent.collab_entries";
const WIRE_SCHEMA: &str = "pastey-collaboration-wire-v1";
/// Entries one event carries, and their bytes (an event is at most 64 KiB).
const MAX_BATCH_ENTRIES: usize = 50;
const MAX_BATCH_BYTES: usize = 40 * 1024;
/// One entry on the wire.
const MAX_WIRE_ENTRY_BYTES: usize = 16 * 1024;
/// Invitations one Bridge may have waiting here.
const MAX_INVITATIONS_PER_BRIDGE: usize = 10;
const MAX_SUBJECT_CHARS: usize = 300;
const MAX_TEXT_BYTES: usize = 2 * 1024;
const MAX_LISTED_PATHS: usize = 20;
/// The code a turn gets when it is asked to stop because its link ended.
pub(crate) const LINK_ENDED_CODE: &str = "native_agent_collaboration_link_ended";

/// A Collaboration uses one Bridge. Only guests name a remote convener.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BridgeLinkV1 {
    pub(crate) bridge_id: String,
    pub(crate) convener: Option<String>,
    pub(crate) peers: Vec<PeerLinkV1>,
    /// The invitation carries ownership metadata on a multi-peer Bridge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    mesh: bool,
}

impl BridgeLinkV1 {
    pub(crate) fn is_home(&self) -> bool {
        self.convener.is_none()
    }

    pub(crate) fn peer(&self, host_ref: &str) -> Option<&PeerLinkV1> {
        self.peers
            .iter()
            .find(|peer| peer.info.host_ref == host_ref)
    }

    pub(crate) fn device_label(&self) -> &str {
        self.convener
            .as_deref()
            .and_then(|host| self.peer(host))
            .or_else(|| self.peers.first())
            .map_or("the other device", |peer| peer.info.label.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PeerLinkV1 {
    pub(crate) info: WirePeerV1,
    pub(crate) accepted: bool,
    /// An advertised peer can wait for direct pairing. Once its pin has
    /// matched, a missing or changed pin ends its membership here.
    #[serde(default)]
    pinned: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct WirePeerV1 {
    pub(crate) host_ref: String,
    pub(crate) fingerprint: String,
    pub(crate) label: String,
}

impl WirePeerV1 {
    fn valid(&self) -> bool {
        crate::host_identity::HostRef::parse(self.host_ref.clone()).is_ok()
            && self
                .fingerprint
                .strip_prefix("device:v1:")
                .is_some_and(|hex| {
                    hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
            && !self.label.trim().is_empty()
            && self.label.chars().count() <= 64
            && !self.label.chars().any(char::is_control)
    }

    fn matches_key(&self, key: &str) -> bool {
        fingerprint_of(key).as_deref() == Some(self.fingerprint.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InvitationMeshV1 {
    convener: String,
    peers: Vec<WirePeerV1>,
    owners: BTreeMap<String, String>,
}

/// Old sealed records used one link, a boolean remote member flag, and
/// one outbox receipt. Their peer is known from the old link itself.
pub(super) fn read_record(json: &str) -> Option<CollaborationRecordV1> {
    let mut value: Value = serde_json::from_str(json).ok()?;
    if let Some(link) = value
        .get("link")
        .filter(|link| link.get("peerHostRef").is_some())
    {
        let host = link.get("peerHostRef")?.as_str()?.to_owned();
        let public_key = link.get("peerDeviceKey")?.as_str()?;
        let converted = BridgeLinkV1 {
            bridge_id: link.get("bridgeId")?.as_str()?.to_owned(),
            convener: (!link.get("home")?.as_bool()?).then(|| host.clone()),
            peers: vec![PeerLinkV1 {
                info: WirePeerV1 {
                    host_ref: host.clone(),
                    fingerprint: fingerprint_of(public_key)?,
                    label: link.get("deviceLabel")?.as_str()?.to_owned(),
                },
                accepted: link.get("accepted")?.as_bool()?,
                pinned: true,
            }],
            mesh: false,
        };
        value["link"] = serde_json::to_value(converted).ok()?;
        for member in value.get_mut("members")?.as_array_mut()? {
            let member = member.as_object_mut()?;
            if member
                .remove("remote")
                .and_then(|value| value.as_bool())
                .unwrap_or_default()
            {
                member.insert("peer".into(), Value::String(host.clone()));
            }
        }
    }
    serde_json::from_value(value).ok()
}

pub(super) fn read_stored_entry(json: &str, link: Option<&BridgeLinkV1>) -> Option<EntryV1> {
    let mut value: Value = serde_json::from_str(json).ok()?;
    let entry = value.as_object_mut()?;
    if let Some(old) = entry
        .get("outbox")
        .filter(|old| old.is_null() || old.get("state").is_some())
    {
        let mut outbox = BTreeMap::new();
        if let (Some(peer), Ok(state)) = (
            link.and_then(|link| link.peers.first()),
            serde_json::from_value::<OutboxV1>(old.clone()),
        ) {
            outbox.insert(peer.info.host_ref.clone(), state);
        }
        entry.insert("outbox".into(), serde_json::to_value(outbox).ok()?);
    }
    serde_json::from_value(value).ok()
}

/// A member invited on the linked device, until its user answers.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemberInviteV1 {
    /// The folder there, as that device names it to this one (`scope:`).
    pub(crate) scope_ref: String,
    /// The invitation reached that device (its receipt).
    #[serde(default)]
    pub(crate) sent: bool,
    /// That device refused it, and this device's user was told once. It is
    /// still offered: the refusal can pass (a share turned on there).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) refused: bool,
}

/// Whether the linked device has stored an entry written here.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum OutboxV1 {
    Pending,
    Delivered {
        at: i64,
    },
    /// The linked device received it and refused to keep it (its bounds or
    /// authorship checks): it is not shown there, and it is not sent again.
    Refused {
        at: i64,
    },
}

/// A member as an invitation describes it: no folder, no session.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct WireMemberV1 {
    pub(crate) alias: String,
    pub(crate) provider: ProviderV1,
    #[serde(default)]
    pub(crate) role: String,
}

impl From<&MemberV1> for WireMemberV1 {
    fn from(member: &MemberV1) -> Self {
        Self {
            alias: member.alias.clone(),
            provider: member.provider,
            role: member.role.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MemberOpV1 {
    Invite,
    Decline,
}

/// `native_agent.collab_member`: an invitation, or declining one.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CollabMemberPayloadV1 {
    pub(crate) schema_version: String,
    pub(crate) request_id: String,
    pub(crate) collaboration_id: String,
    pub(crate) op: MemberOpV1,
    /// The member invited (or declined).
    pub(crate) member: WireMemberV1,
    /// Invite only: the folder the receiving device shares with the sender.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) scope_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) goal: Option<String>,
    /// Invite only: the members already there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) members: Vec<WireMemberV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mesh: Option<InvitationMeshV1>,
}

/// `native_agent.collab_entries`: entries the sender wrote.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CollabEntriesPayloadV1 {
    pub(crate) schema_version: String,
    pub(crate) request_id: String,
    pub(crate) collaboration_id: String,
    pub(crate) entries: Vec<Value>,
}

fn valid_id(value: &str, prefix: &str) -> bool {
    value
        .strip_prefix(prefix)
        .is_some_and(|rest| uuid::Uuid::parse_str(rest).is_ok())
}

/// The replay identity Room Control keeps for one of these events, after a
/// shape check (the handler checks the rest).
pub(crate) fn replay_id(kind: &str, payload: &Value) -> AppResult<String> {
    let refused = || AppError::InvalidInput("Invalid collaboration event.".into());
    let request = payload
        .get("requestId")
        .and_then(Value::as_str)
        .ok_or_else(refused)?;
    if payload.get("schemaVersion").and_then(Value::as_str) != Some(WIRE_SCHEMA)
        || uuid::Uuid::parse_str(request).is_err()
    {
        return Err(refused());
    }
    match kind {
        COLLAB_MEMBER_KIND => {
            serde_json::from_value::<CollabMemberPayloadV1>(payload.clone())
                .map_err(|_| refused())?;
            Ok(format!("native-agent-collab-member:{request}"))
        }
        COLLAB_ENTRIES_KIND => {
            let batch = serde_json::from_value::<CollabEntriesPayloadV1>(payload.clone())
                .map_err(|_| refused())?;
            if batch.entries.is_empty() || batch.entries.len() > MAX_BATCH_ENTRIES {
                return Err(refused());
            }
            Ok(format!("native-agent-collab-entries:{request}"))
        }
        _ => Err(refused()),
    }
}

/// An entry written here, as it crosses: no status, no outbox, no task id,
/// and the turn's outcome code under a name Room Control allows.
pub(crate) fn wire_entry(entry: &EntryV1) -> AppResult<Value> {
    let mut body = serde_json::to_value(&entry.body)?;
    if let Some(object) = body.as_object_mut() {
        if object.get("type").and_then(Value::as_str) == Some("turn") {
            object.remove("taskId");
            if let Some(code) = object.remove("code") {
                object.insert("outcomeCode".into(), code);
            }
        }
    }
    let mut wire = serde_json::json!({
        "id": entry.id,
        "at": entry.at,
        "basis": entry.basis,
        "body": body,
    });
    if let Some(member) = &entry.member {
        wire["member"] = Value::String(member.clone());
    }
    if let Some(owner) = &entry.member_peer {
        wire["memberPeer"] = serde_json::to_value(owner)?;
    }
    if let Some(notice) = entry.plan_notice {
        wire["planNotice"] = serde_json::to_value(notice)?;
    }
    Ok(wire)
}

/// How an attention names an entry the linked device refused.
fn entry_label(body: &EntryBodyV1) -> String {
    match body {
        EntryBodyV1::Message { from, to, .. } => format!("a message from {from} to {to}"),
        EntryBodyV1::Summary { .. } => "a summary".into(),
        EntryBodyV1::Turn { .. } => "a turn's record".into(),
        _ => "an entry".into(),
    }
}

/// What a wire entry claims, before this device checks it.
struct IncomingV1 {
    id: String,
    at: i64,
    member: Option<String>,
    basis: BasisV1,
    body: EntryBodyV1,
    member_peer: Option<WirePeerV1>,
    plan_notice: Option<super::PlanNoticeV1>,
}

fn bounded(text: &str, bytes: usize) -> bool {
    text.len() <= bytes
}

fn paths_bounded(paths: &[String]) -> bool {
    paths.len() <= MAX_LISTED_PATHS
        && paths.iter().all(|path| {
            path.len() <= 1024
                && !Path::new(path).is_absolute()
                && !path.starts_with('/')
                && !path.contains(":\\")
        })
}

/// Reads one wire entry, refusing anything over its bounds or carrying an
/// absolute path.
fn read_wire_entry(value: &Value) -> AppResult<IncomingV1> {
    let refused =
        |why: &str| AppError::InvalidInput(format!("A collaboration entry was refused: {why}."));
    if serde_json::to_vec(value)?.len() > MAX_WIRE_ENTRY_BYTES {
        return Err(refused("it is too large"));
    }
    let object = value
        .as_object()
        .ok_or_else(|| refused("it is not an entry"))?;
    if object.keys().any(|key| {
        ![
            "id",
            "at",
            "member",
            "basis",
            "body",
            "memberPeer",
            "planNotice",
        ]
        .contains(&key.as_str())
    }) {
        return Err(refused("it has unknown fields"));
    }
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id, "entry:"))
        .ok_or_else(|| refused("its id"))?;
    let at = object
        .get("at")
        .and_then(Value::as_i64)
        .ok_or_else(|| refused("its time"))?;
    let member = match object.get("member") {
        None => None,
        Some(Value::String(alias)) if valid_alias(alias) => Some(alias.clone()),
        Some(_) => return Err(refused("its member")),
    };
    let basis: BasisV1 =
        serde_json::from_value(object.get("basis").cloned().unwrap_or(Value::Null))
            .map_err(|_| refused("its basis"))?;
    let mut body = object
        .get("body")
        .cloned()
        .ok_or_else(|| refused("no body"))?;
    if let Some(fields) = body.as_object_mut() {
        if fields.get("type").and_then(Value::as_str) == Some("turn") {
            if fields.contains_key("taskId") || fields.contains_key("code") {
                return Err(refused("a turn names a task"));
            }
            // A task id unique here, never the other device's.
            fields.insert("taskId".into(), Value::String(format!("peer:{id}")));
            if let Some(code) = fields.remove("outcomeCode") {
                fields.insert("code".into(), code);
            }
        }
    }
    let body: EntryBodyV1 = serde_json::from_value(body).map_err(|_| refused("its body"))?;
    let within = match &body {
        EntryBodyV1::Turn {
            code,
            activity,
            files,
            ..
        } => {
            code.as_deref().is_none_or(|code| code.len() <= 128)
                && activity
                    .as_ref()
                    .is_none_or(|activity| paths_bounded(&activity.files))
                && match files {
                    Some(super::FileStateV1::Observed { changes }) => {
                        paths_bounded(&changes.added)
                            && paths_bounded(&changes.changed)
                            && paths_bounded(&changes.removed)
                    }
                    Some(super::FileStateV1::Unavailable { reason }) => bounded(reason, 300),
                    None => true,
                }
        }
        EntryBodyV1::Message {
            from,
            to,
            subject,
            body,
            hop,
        } => {
            (from == USER_ALIAS || from == super::PASTEY_ALIAS || valid_alias(from))
                && (to == USER_ALIAS || valid_alias(to))
                && subject.chars().count() <= MAX_SUBJECT_CHARS
                && !body.trim().is_empty()
                && bounded(body, MAX_MESSAGE_BODY_BYTES)
                && *hop <= super::HOP_LIMIT + 1
        }
        EntryBodyV1::Summary { summary } => [
            &summary.done,
            &summary.decisions,
            &summary.open,
            &summary.next,
        ]
        .iter()
        .all(|field| {
            field
                .as_deref()
                .is_none_or(|text| bounded(text, MAX_TEXT_BYTES))
        }),
        EntryBodyV1::Attention { text } => bounded(text, 1024),
        EntryBodyV1::User { action } => match action {
            UserActionV1::Created { name, goal } => {
                name.chars().count() <= MAX_NAME_CHARS && goal.chars().count() <= MAX_GOAL_CHARS
            }
            UserActionV1::GoalChanged { goal } => goal.chars().count() <= MAX_GOAL_CHARS,
            UserActionV1::RoleChanged { alias, role } => {
                valid_alias(alias) && role.chars().count() <= MAX_ROLE_CHARS
            }
            UserActionV1::MemberResumed { alias } => valid_alias(alias),
            UserActionV1::Decided { entry, .. } => valid_id(entry, "entry:"),
            UserActionV1::Accepted { .. }
            | UserActionV1::Paused
            | UserActionV1::Resumed
            | UserActionV1::Ended
            | UserActionV1::Released
            | UserActionV1::ReleasedForPlanning
            | UserActionV1::ToolsChanged { .. }
            | UserActionV1::AttestationChanged { .. } => true,
            UserActionV1::PreferencesChanged { note } => bounded(note, 1024),
            UserActionV1::ExecutionChanged { alias, name } => {
                alias.as_deref().is_none_or(valid_alias) && name.chars().count() <= 60
            }
            UserActionV1::OptionsChanged {
                alias,
                model,
                effort,
            } => {
                valid_alias(alias)
                    && crate::native_agent::NativeSessionOptionsV1 {
                        model: model.clone(),
                        effort: effort.clone(),
                    }
                    .validate()
                    .is_ok()
            }
        },
        EntryBodyV1::Member { alias, role, .. } => {
            valid_alias(alias) && role.chars().count() <= MAX_ROLE_CHARS
        }
        EntryBodyV1::Grant { alias, .. } => valid_alias(alias),
        EntryBodyV1::PlanSubmitted { proposal } => super::plan::shareable_proposal(proposal),
        EntryBodyV1::PlanProposed {
            revision,
            proposal,
            source_entry_id,
            problems,
        } => {
            *revision > 0
                && super::plan::shareable_proposal(proposal)
                && source_entry_id
                    .as_deref()
                    .is_none_or(|id| valid_id(id, "entry:"))
                && problems.len() <= 11
                && problems.iter().all(|text| bounded(text, 400))
        }
        EntryBodyV1::PlanAccepted { revision, digest } => {
            *revision > 0
                && digest.as_deref().is_some_and(|digest| {
                    digest.len() == super::plan::DIGEST_CHARS
                        && digest.bytes().all(|c| c.is_ascii_hexdigit())
                })
        }
        EntryBodyV1::PlanAdopted {
            revision,
            holds,
            owners,
            ..
        } => {
            *revision > 0
                && holds.len() <= 30
                && owners.len() <= 30
                && holds.iter().all(|(task, peers)| {
                    super::plan::valid_id(task)
                        && !peers.is_empty()
                        && peers.len() <= MAX_MEMBERS
                        && peers
                            .iter()
                            .all(|peer| crate::host_identity::HostRef::parse(peer.clone()).is_ok())
                })
                && owners.iter().all(|(task, peer)| {
                    super::plan::valid_id(task)
                        && crate::host_identity::HostRef::parse(peer.clone()).is_ok()
                })
        }
        EntryBodyV1::PlanApplied { revision } => *revision > 0,
        EntryBodyV1::PlanReady { revision, task } => *revision > 0 && super::plan::valid_id(task),
        EntryBodyV1::PlanAgreement {
            revision,
            task,
            text,
        } => *revision > 0 && super::plan::valid_id(task) && bounded(text, 1024),
        EntryBodyV1::PlanProgress {
            revision,
            items,
            verified,
        } => {
            revision.is_some_and(|revision| revision > 0)
                && super::plan::shareable_progress(items)
                && verified.len() <= items.len()
                && verified.iter().all(|text| {
                    bounded(text, 300)
                        && items.iter().any(|report| {
                            report.done && text.starts_with(&format!("task {}: ", report.task))
                        })
                })
        }
        // An attestation is what this device observed of its own member's
        // turn: it never comes from the other device.
        EntryBodyV1::Attested { .. } => false,
        EntryBodyV1::Wait { on, reason, .. } => {
            (on == USER_ALIAS || valid_alias(on)) && reason.chars().count() <= MAX_SUBJECT_CHARS
        }
        EntryBodyV1::FilesOutside { alias, changes } => {
            valid_alias(alias)
                && paths_bounded(&changes.added)
                && paths_bounded(&changes.changed)
                && paths_bounded(&changes.removed)
        }
    };
    if !within {
        return Err(refused("it is over its bounds"));
    }
    let member_peer = object
        .get("memberPeer")
        .map(|value| {
            let peer: WirePeerV1 = serde_json::from_value(value.clone())
                .map_err(|_| refused("its member's device"))?;
            if !peer.valid() {
                return Err(refused("its member's device"));
            }
            Ok(peer)
        })
        .transpose()?;
    let plan_notice = object
        .get("planNotice")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| refused("its plan notice"))?;
    if plan_notice.is_some()
        && !matches!(&body, EntryBodyV1::Message { from, .. } if from == super::PASTEY_ALIAS)
    {
        return Err(refused("only a Maris message can be a plan notice"));
    }
    Ok(IncomingV1 {
        id: id.to_owned(),
        at,
        member,
        basis,
        body,
        member_peer,
        plan_notice,
    })
}

/// An invitation this device's user has not answered. Host-private: it
/// names the folder here.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InvitationV1 {
    pub(crate) collaboration_id: String,
    pub(crate) bridge_id: String,
    pub(crate) peer_host_ref: String,
    pub(crate) peer_device_key: String,
    pub(crate) device_label: String,
    pub(crate) display_fingerprint: String,
    pub(crate) name: String,
    pub(crate) goal: String,
    pub(crate) members: Vec<WireMemberV1>,
    pub(crate) member: WireMemberV1,
    pub(crate) workspace: String,
    pub(crate) received_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mesh: Option<InvitationMeshV1>,
}

/// What one event sent from here carries, and what its receipt settles.
#[derive(Clone, Debug)]
pub(crate) struct OutgoingV1 {
    pub(crate) bridge_id: String,
    pub(crate) peer_host_ref: String,
    pub(crate) kind: &'static str,
    pub(crate) payload: Value,
    settles: SettlesV1,
}

impl OutgoingV1 {
    /// The entries of a batch, each as an event of its own with a fresh
    /// request id, so that a receipt settles exactly one entry. Empty for
    /// anything but a batch of more than one entry.
    pub(crate) fn singles(&self) -> Vec<OutgoingV1> {
        let SettlesV1::Entries {
            collaboration_id,
            ids,
        } = &self.settles
        else {
            return Vec::new();
        };
        let Some(entries) = self.payload.get("entries").and_then(Value::as_array) else {
            return Vec::new();
        };
        if ids.len() < 2 || entries.len() != ids.len() {
            return Vec::new();
        }
        entries
            .iter()
            .zip(ids)
            .map(|(entry, id)| {
                entries_for(
                    collaboration_id,
                    &self.bridge_id,
                    &self.peer_host_ref,
                    vec![entry.clone()],
                    vec![id.clone()],
                )
            })
            .collect()
    }

    fn entry_count(&self) -> usize {
        match &self.settles {
            SettlesV1::Entries { ids, .. } => ids.len(),
            _ => 0,
        }
    }
}

#[derive(Clone, Debug)]
enum SettlesV1 {
    Invite {
        collaboration_id: String,
        alias: String,
    },
    Decline {
        device_key: String,
    },
    Entries {
        collaboration_id: String,
        ids: Vec<String>,
    },
}

fn pending_for(entry: &EntryV1, peer: &PeerLinkV1) -> bool {
    entry.outbox.get(&peer.info.host_ref) == Some(&OutboxV1::Pending)
        && (peer.accepted
            || matches!(
                entry.body,
                EntryBodyV1::Member {
                    change: MemberChangeV1::Left,
                    ..
                }
            ))
}

fn entries_for(
    id: &str,
    bridge_id: &str,
    host: &str,
    entries: Vec<Value>,
    ids: Vec<String>,
) -> OutgoingV1 {
    OutgoingV1 {
        bridge_id: bridge_id.into(),
        peer_host_ref: host.into(),
        kind: COLLAB_ENTRIES_KIND,
        payload: serde_json::to_value(CollabEntriesPayloadV1 {
            schema_version: WIRE_SCHEMA.into(),
            request_id: uuid::Uuid::new_v4().to_string(),
            collaboration_id: id.into(),
            entries,
        })
        .expect("serializable Journal entries"),
        settles: SettlesV1::Entries {
            collaboration_id: id.into(),
            ids,
        },
    }
}

/// The pin a Bridge has now, as the runtime reads it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PinV1 {
    pub(crate) peer_host_ref: String,
    pub(crate) device_key: String,
}

/// The device that sent an event: its Bridge, HostRef and the key it
/// proved in that session, already checked against the Bridge's pin.
#[derive(Clone, Debug)]
pub(crate) struct SenderV1 {
    local_host_ref: String,
    pub(crate) bridge_id: String,
    pub(crate) peer_host_ref: String,
    pub(crate) device_key: String,
    pub(crate) device_label: String,
    pub(crate) display_fingerprint: String,
}

fn member_from_wire(member: &WireMemberV1, peer: Option<String>, workspace: String) -> MemberV1 {
    MemberV1 {
        alias: member.alias.clone(),
        provider: member.provider,
        workspace,
        role: member.role.clone(),
        peer,
        invite: None,
        options: Default::default(),
        execution: None,
        facts: Vec::new(),
        paused: false,
        grant: None,
        auto_task: None,
        auto_counted: false,
        auto_starts: Vec::new(),
        joined_seq: 0,
        running_plan: None,
        preferences_seen: String::new(),
        note_seen: String::new(),
        plan_rules_seen: String::new(),
        plan_state_seen: String::new(),
        planning_turns: 0,
        stance: None,
    }
}

/// A member of the linked device, as the invite dialog names it.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RemoteMemberInputV1 {
    pub(crate) alias: String,
    pub(crate) provider: ProviderV1,
    #[serde(default)]
    pub(crate) role: String,
    pub(crate) scope_ref: String,
}

impl CollaborationServiceV1 {
    /// Invites a conversation on the device `link` names, in the folder it
    /// shares with this one (`input.scope_ref`). Only the device that
    /// created a collaboration invites, and a collaboration spans at most
    /// one other device. `first_message`, when given, waits for its first
    /// turn there.
    pub(crate) fn invite_member(
        &mut self,
        id: &str,
        link: BridgeLinkV1,
        input: RemoteMemberInputV1,
        first_message: Option<&str>,
    ) -> AppResult<()> {
        let item = self.item(id)?;
        if item.record.state == CollaborationStateV1::Ended {
            return invalid("This collaboration has ended.");
        }
        if item.record.members.len() >= MAX_MEMBERS {
            return invalid(format!(
                "A collaboration has at most {MAX_MEMBERS} members."
            ));
        }
        let target = link
            .peers
            .first()
            .ok_or_else(|| AppError::InvalidInput("Choose a paired device.".into()))?;
        if item.record.plan_first && item.record.link.is_none() {
            return invalid(
                "Invite other devices before releasing a local Pre-plan collaboration.",
            );
        }
        if let Some(existing) = &item.record.link {
            if !existing.is_home() {
                return invalid(format!(
                    "Only {}, which created this collaboration, can invite members.",
                    existing.device_label()
                ));
            }
            if existing.bridge_id != link.bridge_id {
                return invalid("Invite a device paired on this collaboration's Bridge.");
            }
            if existing
                .peer(&target.info.host_ref)
                .is_some_and(|peer| peer.info.fingerprint != target.info.fingerprint)
            {
                return invalid("That device's pairing has changed.");
            }
        }
        let host = target.info.host_ref.clone();
        let alias = input.alias.trim().to_owned();
        if !valid_alias(&alias) || alias == USER_ALIAS {
            return invalid(format!("\"{alias}\" is not a usable alias."));
        }
        if item.member(&alias).is_some() {
            return invalid(format!("Two members are called \"{alias}\"."));
        }
        if input.role.chars().count() > MAX_ROLE_CHARS {
            return invalid(format!(
                "{alias}'s role is over {MAX_ROLE_CHARS} characters."
            ));
        }
        if !input.scope_ref.starts_with("scope:") || input.scope_ref.len() > 64 {
            return invalid("Choose a folder that device shares with this one.");
        }
        let first_message = first_message.map(str::trim).filter(|text| !text.is_empty());
        if first_message.is_some_and(|text| text.len() > MAX_MESSAGE_BODY_BYTES) {
            return invalid(format!("A message is 1 to {MAX_MESSAGE_BODY_BYTES} bytes."));
        }
        let role = input.role.trim().to_owned();
        let item = self.item_mut(id)?;
        let newly_linked = item.record.link.is_none();
        if let Some(existing) = &mut item.record.link {
            existing.mesh |= link.mesh || existing.peer(&host).is_none();
            if existing.peer(&host).is_none() {
                existing.peers.push(target.clone());
            }
        } else {
            item.record.link = Some(link);
        }
        item.record.members.push(MemberV1 {
            options: Default::default(),
            execution: None,
            facts: Vec::new(),
            preferences_seen: String::new(),
            note_seen: String::new(),
            plan_rules_seen: String::new(),
            plan_state_seen: String::new(),
            planning_turns: 0,
            stance: None,
            alias: alias.clone(),
            provider: input.provider,
            workspace: String::new(),
            role: role.clone(),
            paused: false,
            grant: None,
            auto_task: None,
            auto_counted: false,
            auto_starts: Vec::new(),
            joined_seq: 0,
            running_plan: None,
            peer: Some(host),
            invite: Some(MemberInviteV1 {
                scope_ref: input.scope_ref,
                sent: false,
                refused: false,
            }),
        });
        if newly_linked {
            self.rewrite_journal(id)?;
        } else {
            self.save_record(id)?;
        }
        // Collaborations written before the readiness gate can already be
        // released without a Journal entry. Send the convener's release
        // fact so a newly accepted guest can follow it.
        if self.item(id)?.record.released
            && !self.item(id)?.entries.iter().any(|entry| {
                entry.host.is_none()
                    && matches!(
                        entry.body,
                        EntryBodyV1::User {
                            action: UserActionV1::Released | UserActionV1::ReleasedForPlanning
                        }
                    )
            })
        {
            self.append(
                id,
                None,
                BasisV1::User,
                EntryBodyV1::User {
                    action: UserActionV1::Released,
                },
                None,
            )?;
        }
        self.append(
            id,
            Some(&alias),
            BasisV1::User,
            EntryBodyV1::Member {
                alias: alias.clone(),
                provider: input.provider,
                role,
                change: MemberChangeV1::Invited,
            },
            None,
        )?;
        if let Some(text) = first_message {
            self.user_message(id, &alias, text)?;
        }
        Ok(())
    }

    fn matches_destination(&self, paths: &crate::storage::AppPaths, sent: &OutgoingV1) -> bool {
        let Some(pin) = pin_of(paths, &sent.bridge_id, Some(&sent.peer_host_ref)) else {
            return false;
        };
        let id = match &sent.settles {
            SettlesV1::Invite {
                collaboration_id, ..
            }
            | SettlesV1::Entries {
                collaboration_id, ..
            } => collaboration_id,
            SettlesV1::Decline { device_key } => {
                return *device_key == pin.device_key
                    && self
                        .declines
                        .iter()
                        .any(|decline| decline.payload == sent.payload)
            }
        };
        let Some(item) = self.items.get(id) else {
            return false;
        };
        let Some(peer) = item
            .record
            .link
            .as_ref()
            .filter(|link| link.bridge_id == sent.bridge_id)
            .and_then(|link| link.peer(&sent.peer_host_ref))
            .filter(|peer| peer.info.matches_key(&pin.device_key))
        else {
            return false;
        };
        match &sent.settles {
            SettlesV1::Invite { alias, .. } => item
                .member(alias)
                .filter(|member| member.peer.as_deref() == Some(sent.peer_host_ref.as_str()))
                .and_then(|member| member.invite.as_ref())
                .is_some_and(|invite| {
                    !invite.sent
                        && sent.payload["scopeRef"].as_str() == Some(invite.scope_ref.as_str())
                }),
            SettlesV1::Entries { ids, .. } => ids.iter().all(|id| {
                item.entries
                    .iter()
                    .any(|entry| entry.id == *id && pending_for(entry, peer))
            }),
            SettlesV1::Decline { .. } => false,
        }
    }

    /// Invitations precede Journal entries. Each peer gets a separate batch
    /// and receipt, even when two peers need the same entries.
    pub(crate) fn outgoing(&mut self, local_host_ref: &str) -> Vec<OutgoingV1> {
        let mut out = Vec::new();
        let mut unsendable = Vec::new();
        for item in self.items.values() {
            let Some(link) = &item.record.link else {
                continue;
            };
            for member in &item.record.members {
                let Some(invite) = member.invite.as_ref().filter(|invite| !invite.sent) else {
                    continue;
                };
                let Some(host) = member.peer.as_deref() else {
                    continue;
                };
                // An earlier invitation for the same alias must be withdrawn
                // there before a replacement can be shown.
                if item.entries.iter().any(|entry| entry.outbox.get(host) == Some(&OutboxV1::Pending)
                    && matches!(&entry.body, EntryBodyV1::Member { alias, change: MemberChangeV1::Left, .. } if alias == &member.alias))
                {
                    continue;
                }
                let roster: Vec<_> = item
                    .record
                    .members
                    .iter()
                    .filter(|other| other.invite.is_none())
                    .collect();
                let mesh = link.mesh.then(|| InvitationMeshV1 {
                    convener: local_host_ref.to_owned(),
                    peers: link
                        .peers
                        .iter()
                        .filter(|peer| peer.accepted && peer.info.host_ref != host)
                        .map(|peer| peer.info.clone())
                        .collect(),
                    owners: roster
                        .iter()
                        .filter_map(|other| {
                            Some((other.alias.clone(), other.peer.as_ref()?.clone()))
                        })
                        .collect(),
                });
                out.push(OutgoingV1 {
                    bridge_id: link.bridge_id.clone(),
                    peer_host_ref: host.to_owned(),
                    kind: COLLAB_MEMBER_KIND,
                    payload: serde_json::to_value(CollabMemberPayloadV1 {
                        schema_version: WIRE_SCHEMA.into(),
                        request_id: uuid::Uuid::new_v4().to_string(),
                        collaboration_id: item.record.id.clone(),
                        op: MemberOpV1::Invite,
                        member: WireMemberV1::from(member),
                        scope_ref: Some(invite.scope_ref.clone()),
                        name: Some(item.record.name.clone()),
                        goal: Some(item.record.goal.clone()),
                        members: roster.into_iter().map(WireMemberV1::from).collect(),
                        mesh,
                    })
                    .expect("serializable invitation"),
                    settles: SettlesV1::Invite {
                        collaboration_id: item.record.id.clone(),
                        alias: member.alias.clone(),
                    },
                });
            }
        }
        out.extend(self.declines.iter().cloned());
        for item in self.items.values() {
            let Some(link) = &item.record.link else {
                continue;
            };
            for peer in &link.peers {
                let host = &peer.info.host_ref;
                let mut batch = Vec::new();
                let mut ids = Vec::new();
                let mut bytes = 2;
                for entry in item.entries.iter().filter(|entry| pending_for(entry, peer)) {
                    let wire = wire_entry(entry).ok();
                    let size = wire
                        .as_ref()
                        .and_then(|wire| serde_json::to_vec(wire).ok())
                        .map_or(usize::MAX, |bytes| bytes.len());
                    let Some(wire) = wire.filter(|_| size <= MAX_WIRE_ENTRY_BYTES) else {
                        unsendable.push((item.record.id.clone(), host.clone(), entry.id.clone()));
                        continue;
                    };
                    if batch.len() >= MAX_BATCH_ENTRIES || bytes + size + 1 > MAX_BATCH_BYTES {
                        out.push(entries_for(
                            &item.record.id,
                            &link.bridge_id,
                            host,
                            std::mem::take(&mut batch),
                            std::mem::take(&mut ids),
                        ));
                        bytes = 2;
                    }
                    bytes += size + 1;
                    batch.push(wire);
                    ids.push(entry.id.clone());
                }
                if !batch.is_empty() {
                    out.push(entries_for(
                        &item.record.id,
                        &link.bridge_id,
                        host,
                        batch,
                        ids,
                    ));
                }
            }
        }
        for (id, host, entry) in unsendable {
            let _ = self.settle_entries(
                &id,
                &host,
                &[entry],
                false,
                "An entry exceeded the Journal's wire limit",
            );
        }
        out
    }

    pub(crate) fn delivered(&mut self, sent: &OutgoingV1) -> AppResult<()> {
        match &sent.settles {
            SettlesV1::Invite {
                collaboration_id,
                alias,
            } => {
                if let Some(invite) = self
                    .items
                    .get_mut(collaboration_id)
                    .and_then(|item| item.member_mut(alias))
                    .filter(|member| member.peer.as_deref() == Some(&sent.peer_host_ref))
                    .and_then(|member| member.invite.as_mut())
                    .filter(|invite| sent.payload["scopeRef"].as_str() == Some(&invite.scope_ref))
                {
                    invite.sent = true;
                    self.save_record(collaboration_id)?;
                }
            }
            SettlesV1::Decline { .. } => {
                self.declines
                    .retain(|decline| decline.payload != sent.payload);
            }
            SettlesV1::Entries {
                collaboration_id,
                ids,
            } => {
                self.settle_entries(collaboration_id, &sent.peer_host_ref, ids, true, "")?;
            }
        }
        Ok(())
    }

    pub(crate) fn refused(&mut self, sent: &OutgoingV1) -> AppResult<()> {
        let SettlesV1::Entries {
            collaboration_id,
            ids,
        } = &sent.settles
        else {
            return Ok(());
        };
        self.settle_entries(collaboration_id, &sent.peer_host_ref, ids, false, "")
    }

    /// The linked device refused an invitation before acting on it. It stays
    /// unsent, so a later pass offers it again; this device's user is told
    /// once, since until then nothing waits there for that device's user.
    pub(crate) fn refused_offer(&mut self, sent: &OutgoingV1) -> AppResult<()> {
        let SettlesV1::Invite {
            collaboration_id,
            alias,
        } = &sent.settles
        else {
            return Ok(());
        };
        let Some(item) = self.items.get_mut(collaboration_id) else {
            return Ok(());
        };
        let label = item
            .record
            .link
            .as_ref()
            .and_then(|link| link.peer(&sent.peer_host_ref))
            .map_or_else(|| "The other device".to_owned(), |peer| peer.info.label.clone());
        let Some(invite) = item
            .member_mut(alias)
            .filter(|member| member.peer.as_deref() == Some(&sent.peer_host_ref))
            .and_then(|member| member.invite.as_mut())
            .filter(|invite| !invite.sent && !invite.refused && sent.payload["scopeRef"].as_str() == Some(&invite.scope_ref))
        else {
            return Ok(());
        };
        invite.refused = true;
        self.save_record(collaboration_id)?;
        self.attention(
            collaboration_id,
            None,
            format!(
                "{label} refused the invitation for {alias}, so nothing waits there for its user yet. Its folder may not be shared with this device with Sessions and Agent requests on, or its conversation may already be in another collaboration there. Maris keeps offering it."
            ),
        )
    }

    fn settle_entries(
        &mut self,
        id: &str,
        peer: &str,
        ids: &[String],
        kept: bool,
        reason: &str,
    ) -> AppResult<()> {
        let Some(item) = self.items.get(id) else {
            return Ok(());
        };
        let Some(link) = item.record.link.as_ref().and_then(|link| link.peer(peer)) else {
            return Ok(());
        };
        let label = link.info.label.clone();
        let at = now();
        let changed: Vec<_> = item
            .entries
            .iter()
            .filter(|entry| {
                ids.contains(&entry.id) && entry.outbox.get(peer) == Some(&OutboxV1::Pending)
            })
            .cloned()
            .collect();
        for mut entry in changed {
            entry.outbox.insert(
                peer.to_owned(),
                if kept {
                    OutboxV1::Delivered { at }
                } else {
                    OutboxV1::Refused { at }
                },
            );
            self.save_entry(id, &entry)?;
            let what = entry_label(&entry.body);
            let private_refusal = matches!(entry.body, EntryBodyV1::PlanAccepted { .. });
            if let Some(current) = self
                .item_mut(id)?
                .entries
                .iter_mut()
                .find(|current| current.id == entry.id)
            {
                *current = entry;
            }
            if !kept && !private_refusal {
                let text = if reason.is_empty() {
                    format!("{label} refused {what} written here.")
                } else {
                    format!("{reason}: {what} for {label}.")
                };
                self.attention(id, None, text)?;
            }
        }
        Ok(())
    }

    /// An invitation from `sender`, whose `workspace` the caller resolved
    /// from the folder that device was given here.
    pub(crate) fn receive_invitation(
        &mut self,
        sender: &SenderV1,
        mut payload: CollabMemberPayloadV1,
        workspace: &Path,
    ) -> AppResult<()> {
        if !valid_id(&payload.collaboration_id, "collaboration:")
            || !valid_alias(&payload.member.alias)
        {
            return invalid("Invalid invitation.");
        }
        let name = payload.name.unwrap_or_default();
        let goal = payload.goal.unwrap_or_default();
        if name.trim().is_empty()
            || name.chars().count() > MAX_NAME_CHARS
            || goal.chars().count() > MAX_GOAL_CHARS
            || payload.member.role.chars().count() > MAX_ROLE_CHARS
            || payload.members.len() >= MAX_MEMBERS
            || payload.members.iter().any(|member| {
                !valid_alias(&member.alias)
                    || member.alias == payload.member.alias
                    || member.role.chars().count() > MAX_ROLE_CHARS
            })
        {
            return invalid("Invalid invitation.");
        }
        let aliases: BTreeSet<_> = payload
            .members
            .iter()
            .map(|member| member.alias.as_str())
            .collect();
        if aliases.len() != payload.members.len()
            || aliases.contains(USER_ALIAS)
            || payload.member.alias == USER_ALIAS
        {
            return invalid("Invalid invitation roster.");
        }
        if let Some(mesh) = &payload.mesh {
            let peers: BTreeSet<_> = mesh
                .peers
                .iter()
                .map(|peer| peer.host_ref.as_str())
                .collect();
            if mesh.convener != sender.peer_host_ref
                || peers.len() != mesh.peers.len()
                || peers.len() >= MAX_MEMBERS
                || mesh.peers.iter().any(|peer| {
                    !peer.valid()
                        || peer.host_ref == sender.peer_host_ref
                        || peer.host_ref == sender.local_host_ref
                })
                || mesh.owners.iter().any(|(alias, peer)| {
                    !aliases.contains(alias.as_str())
                        || (!peers.contains(peer.as_str()) && peer != &sender.local_host_ref)
                })
            {
                return invalid("Invalid invitation devices.");
            }
        }
        let workspace = canonical_workspace(&workspace.to_string_lossy())?;
        if let Some(item) = self.items.get(&payload.collaboration_id) {
            if item.record.state == CollaborationStateV1::Ended
                || !item.record.link.as_ref().is_some_and(|link| {
                    link.convener.as_deref() == Some(sender.peer_host_ref.as_str())
                        && link.bridge_id == sender.bridge_id
                        && link
                            .peer(&sender.peer_host_ref)
                            .is_some_and(|peer| peer.info.matches_key(&sender.device_key))
                })
            {
                return invalid("That collaboration is already here.");
            }
            if let Some(member) = item.member(&payload.member.alias) {
                if member.peer.is_none()
                    && member.provider == payload.member.provider
                    && Path::new(&member.workspace) == workspace
                {
                    return Ok(());
                }
                return invalid("That alias is already in the collaboration.");
            }
            if item.record.members.len() >= MAX_MEMBERS {
                return invalid("This collaboration is full.");
            }
        }
        if !self.items.contains_key(&payload.collaboration_id) {
            if let Some(mesh) = &mut payload.mesh {
                payload.members.retain(|member| {
                    mesh.owners.get(&member.alias) != Some(&sender.local_host_ref)
                });
                mesh.owners
                    .retain(|_, owner| owner != &sender.local_host_ref);
            }
        }
        if self
            .member_of(payload.member.provider, &workspace)
            .is_some()
        {
            return invalid("That conversation is already in a collaboration.");
        }
        let key = (
            payload.collaboration_id.clone(),
            payload.member.alias.clone(),
        );
        if let Some(pending) = self.invitations.get(&key) {
            if pending.bridge_id == sender.bridge_id
                && pending.peer_host_ref == sender.peer_host_ref
                && pending.peer_device_key == sender.device_key
                && pending.member == payload.member
                && Path::new(&pending.workspace) == workspace
            {
                return Ok(());
            }
            return invalid("A different invitation for that alias is already here.");
        }
        let waiting = self
            .invitations
            .values()
            .filter(|invitation| invitation.bridge_id == sender.bridge_id)
            .count();
        if waiting >= MAX_INVITATIONS_PER_BRIDGE {
            return invalid("Too many invitations from that device are waiting.");
        }
        let invitation = InvitationV1 {
            collaboration_id: payload.collaboration_id,
            bridge_id: sender.bridge_id.clone(),
            peer_host_ref: sender.peer_host_ref.clone(),
            peer_device_key: sender.device_key.clone(),
            device_label: sender.device_label.clone(),
            display_fingerprint: sender.display_fingerprint.clone(),
            name,
            goal,
            members: payload.members,
            member: payload.member,
            workspace: workspace.to_string_lossy().into_owned(),
            received_at: now(),
            mesh: payload.mesh,
        };
        self.save_invitation(&invitation)?;
        self.invitations.insert(key, invitation);
        Ok(())
    }

    pub(crate) fn invitations(&self) -> Vec<InvitationV1> {
        let mut list: Vec<InvitationV1> = self.invitations.values().cloned().collect();
        list.sort_by_key(|invitation| std::cmp::Reverse(invitation.received_at));
        list
    }

    /// This device's user answers an invitation. Accepting needs the folder
    /// still shared with that device as it was (`share_holds`) and the pin
    /// unchanged (`pin`); it creates this device's copy of the
    /// collaboration, whose first entries tell the other device.
    pub(crate) fn answer_invitation(
        &mut self,
        collaboration_id: &str,
        alias: &str,
        accept: bool,
        pin: Option<PinV1>,
        share_holds: bool,
    ) -> AppResult<()> {
        let key = (collaboration_id.to_owned(), alias.to_owned());
        let Some(invitation) = self.invitations.get(&key).cloned() else {
            return invalid("That invitation is no longer here.");
        };
        let pinned = pin.is_some_and(|pin| {
            pin.device_key == invitation.peer_device_key
                && pin.peer_host_ref == invitation.peer_host_ref
        });
        if !accept {
            self.invitations.remove(&key);
            self.delete_invitation(&invitation);
            if pinned {
                let payload = serde_json::to_value(CollabMemberPayloadV1 {
                    schema_version: WIRE_SCHEMA.into(),
                    request_id: uuid::Uuid::new_v4().to_string(),
                    collaboration_id: invitation.collaboration_id.clone(),
                    op: MemberOpV1::Decline,
                    member: invitation.member.clone(),
                    scope_ref: None,
                    name: None,
                    goal: None,
                    members: Vec::new(),
                    mesh: None,
                })?;
                self.declines.push(OutgoingV1 {
                    bridge_id: invitation.bridge_id.clone(),
                    peer_host_ref: invitation.peer_host_ref.clone(),
                    kind: COLLAB_MEMBER_KIND,
                    payload,
                    settles: SettlesV1::Decline {
                        device_key: invitation.peer_device_key,
                    },
                });
            }
            return Ok(());
        }
        if !pinned {
            return invalid(format!(
                "{} is no longer paired with this device by the same key.",
                invitation.device_label
            ));
        }
        if !share_holds {
            return invalid("That folder is no longer shared with that device with Sessions and Agent requests on.");
        }
        let workspace = canonical_workspace(&invitation.workspace)?;
        if self
            .member_of(invitation.member.provider, &workspace)
            .is_some()
        {
            return invalid("That conversation is already in a collaboration.");
        }
        let local = member_from_wire(
            &invitation.member,
            None,
            workspace.to_string_lossy().into_owned(),
        );
        if let Some(item) = self.items.get_mut(collaboration_id) {
            if item.record.state == CollaborationStateV1::Ended
                || !item.record.link.as_ref().is_some_and(|link| {
                    link.bridge_id == invitation.bridge_id
                        && link.convener.as_deref() == Some(invitation.peer_host_ref.as_str())
                        && link
                            .peer(&invitation.peer_host_ref)
                            .is_some_and(|peer| peer.info.matches_key(&invitation.peer_device_key))
                })
                || item.member(alias).is_some()
                || item.record.members.len() >= MAX_MEMBERS
            {
                return invalid("That invitation no longer fits this collaboration.");
            }
            item.record.members.push(local);
        } else {
            let mut members: Vec<_> = invitation
                .members
                .iter()
                .map(|member| {
                    let owner = invitation
                        .mesh
                        .as_ref()
                        .and_then(|mesh| mesh.owners.get(&member.alias))
                        .unwrap_or(&invitation.peer_host_ref);
                    member_from_wire(member, Some(owner.clone()), String::new())
                })
                .collect();
            members.push(local);
            let mut peers = vec![PeerLinkV1 {
                info: WirePeerV1 {
                    host_ref: invitation.peer_host_ref.clone(),
                    fingerprint: fingerprint_of(&invitation.peer_device_key).ok_or_else(|| {
                        AppError::InvalidInput("Invalid inviting device key.".into())
                    })?,
                    label: invitation.device_label.clone(),
                },
                accepted: true,
                pinned: true,
            }];
            if let Some(mesh) = &invitation.mesh {
                peers.extend(mesh.peers.iter().cloned().map(|info| PeerLinkV1 {
                    info,
                    accepted: true,
                    pinned: false,
                }));
            }
            let record = CollaborationRecordV1 {
                execution: None,
                released: false,
                no_progress: 0,
                preferences_note: String::new(),
                plan_first: false,
                tools: false,
                pull: false,
                attestation: false,
                phase: super::PhaseV1::Implementing,
                adopted: None,
                schema_version: SCHEMA_VERSION.into(),
                id: invitation.collaboration_id.clone(),
                name: invitation.name.clone(),
                goal: invitation.goal.clone(),
                state: CollaborationStateV1::Active,
                created_at: now(),
                members,
                link: Some(BridgeLinkV1 {
                    bridge_id: invitation.bridge_id.clone(),
                    convener: Some(invitation.peer_host_ref.clone()),
                    peers,
                    mesh: invitation.mesh.is_some(),
                }),
            };
            self.items.insert(
                collaboration_id.to_owned(),
                CollaborationV1 {
                    record,
                    entries: Vec::new(),
                },
            );
        }
        self.save_record(collaboration_id)?;
        self.invitations.remove(&key);
        self.delete_invitation(&invitation);
        self.append(
            collaboration_id,
            None,
            BasisV1::User,
            EntryBodyV1::User {
                action: UserActionV1::Accepted {
                    alias: invitation.member.alias.clone(),
                },
            },
            None,
        )?;
        let member = &invitation.member;
        self.append(
            collaboration_id,
            Some(&member.alias),
            BasisV1::Fact,
            EntryBodyV1::Member {
                alias: member.alias.clone(),
                provider: member.provider,
                role: member.role.clone(),
                change: MemberChangeV1::Joined,
            },
            None,
        )?;
        let item = self.item_mut(collaboration_id)?;
        let seq = item.entries.last().map_or(0, |entry| entry.seq);
        if let Some(joined) = item.member_mut(&member.alias) {
            joined.joined_seq = seq;
        }
        self.save_record(collaboration_id)
    }

    /// The linked device declined an invitation from here.
    pub(crate) fn receive_decline(
        &mut self,
        sender: &SenderV1,
        payload: CollabMemberPayloadV1,
    ) -> AppResult<()> {
        let id = payload.collaboration_id;
        let item = self.item(&id)?;
        let linked = item.record.link.as_ref().is_some_and(|link| {
            link.is_home()
                && link.bridge_id == sender.bridge_id
                && link
                    .peer(&sender.peer_host_ref)
                    .is_some_and(|peer| peer.info.matches_key(&sender.device_key))
        });
        let invited = item.member(&payload.member.alias).is_some_and(|member| {
            member.invite.is_some() && member.peer.as_deref() == Some(sender.peer_host_ref.as_str())
        });
        if !linked || !invited {
            return invalid("No such invitation.");
        }
        let alias = payload.member.alias;
        let (provider, role) = item
            .member(&alias)
            .map(|member| (member.provider, member.role.clone()))
            .expect("invited");
        self.drop_remote_member(
            &id,
            &alias,
            &format!("{alias} was declined on {}", sender.device_label),
        )?;
        self.append(
            &id,
            Some(&alias),
            BasisV1::Fact,
            EntryBodyV1::Member {
                alias: alias.clone(),
                provider,
                role,
                change: MemberChangeV1::Declined,
            },
            None,
        )
        .map(|_| ())
    }

    /// Removes a member of the linked device here: what waited for it is
    /// not delivered. Publishing stops when none is left.
    pub(super) fn withdraw_remote_member(
        &mut self,
        id: &str,
        alias: &str,
        host: &str,
    ) -> AppResult<()> {
        let item = self.item(id)?;
        let member = item.member(alias).expect("member to withdraw");
        let link = item.record.link.as_ref().expect("remote member has a link");
        let info = link
            .mesh
            .then(|| link.peer(host).expect("member's peer").info.clone());
        let invited = member.invite.is_some();
        let body = EntryBodyV1::Member {
            alias: alias.into(),
            provider: member.provider,
            role: member.role.clone(),
            change: MemberChangeV1::Left,
        };
        let reason = if invited {
            format!("{alias}'s invitation was withdrawn")
        } else {
            format!("{alias} left the collaboration")
        };
        self.drop_remote_member(id, alias, &reason)?;
        let entry = self.append_entry(id, Some(alias), BasisV1::User, body, None, info)?;
        let stored = self
            .item_mut(id)?
            .entries
            .iter_mut()
            .find(|current| current.id == entry)
            .expect("new entry");
        stored.outbox.insert(host.into(), OutboxV1::Pending);
        let stored = stored.clone();
        self.save_entry(id, &stored)
    }

    pub(super) fn drop_remote_member(
        &mut self,
        id: &str,
        alias: &str,
        reason: &str,
    ) -> AppResult<()> {
        let item = self.item(id)?;
        let Some(host) = item.member(alias).and_then(|member| member.peer.clone()) else {
            return Ok(());
        };
        let pending: Vec<_> = item
            .entries
            .iter()
            .filter(|entry| {
                entry.host.is_none()
                    && entry.addressed_to(alias)
                    && entry.status == Some(StatusV1::Elsewhere)
                    && entry
                        .outbox
                        .get(&host)
                        .is_none_or(|state| *state == OutboxV1::Pending)
            })
            .map(|entry| entry.id.clone())
            .collect();
        for entry_id in pending {
            self.set_status(
                id,
                &entry_id,
                StatusV1::Undeliverable {
                    reason: reason.into(),
                },
            )?;
        }
        let item = self.item_mut(id)?;
        item.record.members.retain(|member| member.alias != alias);
        if let Some(link) = item.record.link.as_mut() {
            let still_has_members = item.record.members.iter().any(|member| {
                member.peer.as_deref() == Some(host.as_str()) && member.invite.is_none()
            });
            if !still_has_members && link.convener.as_deref() != Some(host.as_str()) {
                if let Some(peer) = link
                    .peers
                    .iter_mut()
                    .find(|peer| peer.info.host_ref == host)
                {
                    peer.accepted = false;
                }
                for entry in &mut item.entries {
                    if entry.outbox.get(&host) == Some(&OutboxV1::Pending)
                        && !matches!(
                            entry.body,
                            EntryBodyV1::Member {
                                change: MemberChangeV1::Left,
                                ..
                            }
                        )
                    {
                        entry.outbox.remove(&host);
                    }
                }
                return self.rewrite_journal(id);
            }
        }
        self.save_record(id)
    }

    /// Receipts are per entry. A known id only counts as a retry from the
    /// same authenticated author with the same content.
    pub(crate) fn receive_entries(
        &mut self,
        sender: &SenderV1,
        payload: CollabEntriesPayloadV1,
    ) -> AppResult<usize> {
        let id = payload.collaboration_id;
        if serde_json::to_vec(&payload.entries)?.len() > MAX_BATCH_BYTES {
            return invalid("That Journal batch is too large.");
        }
        if !self.items.contains_key(&id) {
            let mut refused = 0;
            for value in &payload.entries {
                let Ok(entry) = read_wire_entry(value) else {
                    refused += 1;
                    continue;
                };
                let EntryBodyV1::Member {
                    alias,
                    provider,
                    change: MemberChangeV1::Left,
                    ..
                } = entry.body
                else {
                    refused += 1;
                    continue;
                };
                if entry.member.as_deref() != Some(alias.as_str())
                    || entry
                        .member_peer
                        .as_ref()
                        .is_some_and(|peer| peer.host_ref != sender.local_host_ref)
                {
                    refused += 1;
                    continue;
                }
                let key = (id.clone(), alias);
                let Some(invitation) = self.invitations.get(&key) else {
                    continue;
                };
                if invitation.bridge_id != sender.bridge_id
                    || invitation.peer_host_ref != sender.peer_host_ref
                    || invitation.peer_device_key != sender.device_key
                    || invitation.member.provider != provider
                {
                    refused += 1;
                    continue;
                }
                let invitation = invitation.clone();
                self.invitations.remove(&key);
                self.delete_invitation(&invitation);
            }
            return Ok(refused);
        }
        let link = self.item(&id)?.record.link.as_ref();
        if !link.is_some_and(|link| {
            link.bridge_id == sender.bridge_id
                && link
                    .peer(&sender.peer_host_ref)
                    .is_some_and(|peer| peer.info.matches_key(&sender.device_key))
        }) {
            return invalid("That collaboration does not span that device.");
        }
        let mut refused = 0;
        let mut privately_refused = 0;
        for value in &payload.entries {
            let Ok(entry) = read_wire_entry(value) else {
                refused += 1;
                continue;
            };
            if let Some(known) = self
                .item(&id)?
                .entries
                .iter()
                .find(|known| known.id == entry.id)
            {
                if known.host.as_deref() != Some(sender.peer_host_ref.as_str())
                    || known.at != entry.at
                    || known.basis != entry.basis
                    || known.member != entry.member
                    || known.body != entry.body
                    || known.member_peer != entry.member_peer
                    || known.plan_notice != entry.plan_notice
                {
                    refused += 1;
                } else if self.apply_peer_plan(&id, &entry).is_err() {
                    refused += 1;
                }
                continue;
            }
            match self.store_peer_entry(&id, sender, entry) {
                Ok(true) => {}
                Ok(false) => privately_refused += 1,
                Err(_) => refused += 1,
            }
        }
        if refused > 0 {
            self.attention(&id, None, format!(
                "Maris refused {refused} entr{} from {}: over its bounds, or about members it does not run.",
                if refused == 1 { "y" } else { "ies" }, sender.device_label,
            ))?;
        }
        Ok(refused + privately_refused)
    }

    /// False means the entry was refused and the author was notified privately.
    fn store_peer_entry(
        &mut self,
        id: &str,
        sender: &SenderV1,
        entry: IncomingV1,
    ) -> AppResult<bool> {
        let item = self.item(id)?;
        let link = item.record.link.as_ref().expect("checked link");
        let from_convener = link.convener.as_deref() == Some(sender.peer_host_ref.as_str());
        let home = link.is_home();
        let mesh = link.mesh;
        let sender_accepted = link
            .peer(&sender.peer_host_ref)
            .is_some_and(|peer| peer.accepted);
        let owns = |alias: &str| {
            item.member(alias)
                .is_some_and(|member| member.peer.as_deref() == Some(sender.peer_host_ref.as_str()))
        };
        let active_owner = |alias: &str| {
            owns(alias)
                && item
                    .member(alias)
                    .is_some_and(|member| member.invite.is_none())
        };
        let owned_roster = entry.member_peer.as_ref();
        if owned_roster.is_some()
            && !(from_convener && matches!(entry.body, EntryBodyV1::Member { .. }))
        {
            return invalid("Only the convener announces ownership.");
        }
        let valid = match (&entry.body, entry.member.as_deref()) {
            (
                EntryBodyV1::Member {
                    alias,
                    provider,
                    change: MemberChangeV1::Joined,
                    ..
                },
                Some(member),
            ) if member == alias => {
                if from_convener {
                    let owner = owned_roster
                        .map_or(sender.peer_host_ref.as_str(), |peer| peer.host_ref.as_str());
                    item.member(alias).is_none_or(|known| {
                        known.provider == *provider
                            && match known.peer.as_deref() {
                                Some(peer) => peer == owner,
                                None => owner == sender.local_host_ref,
                            }
                    }) && owned_roster.is_none_or(|info| {
                        link.peer(owner).is_none_or(|peer| {
                            peer.info.fingerprint == info.fingerprint || !peer.accepted
                        })
                    })
                } else {
                    owns(alias)
                        && item
                            .member(alias)
                            .is_some_and(|known| known.provider == *provider)
                }
            }
            (
                EntryBodyV1::Member {
                    alias,
                    change: MemberChangeV1::Left,
                    ..
                },
                Some(member),
            ) if member == alias => {
                if let Some(owner) = owned_roster {
                    item.member(alias).is_none_or(|known| {
                        known.peer.as_deref().unwrap_or(&sender.local_host_ref) == owner.host_ref
                    })
                } else {
                    active_owner(alias)
                        || (from_convener
                            && item.member(alias).is_none_or(|known| {
                                known.peer.as_deref() == Some(sender.peer_host_ref.as_str())
                                    || (!mesh && known.peer.is_none())
                            }))
                }
            }
            (EntryBodyV1::Member { alias, .. }, Some(member)) => {
                member == alias && from_convener && owned_roster.is_none()
            }
            (EntryBodyV1::Member { .. }, None) => false,
            (EntryBodyV1::Message { from, to, .. }, member) if from == USER_ALIAS => {
                sender_accepted && entry.basis == BasisV1::User && member == Some(to.as_str())
            }
            (EntryBodyV1::Message { from, to, hop, .. }, None) if from == super::PASTEY_ALIAS => {
                from_convener && entry.basis == BasisV1::Fact && *hop == 0 && entry.plan_notice.is_some()
                    && item.member(to).is_some_and(|member| member.peer.is_none())
            }
            (EntryBodyV1::Attention { text }, Some(member)) if text.starts_with(super::REFUSED_BLOCK) => {
                from_convener && entry.basis == BasisV1::Fact && item.member(member).is_some_and(|member| member.peer.is_none())
            }
            (EntryBodyV1::PlanSubmitted { .. }, Some(member)) => {
                home && item.record.plan_first && sender_accepted && active_owner(member) && entry.basis == BasisV1::Claim
            }
            (EntryBodyV1::PlanProposed { revision, .. }, Some(_)) => {
                from_convener && item.record.plan_first && entry.basis == BasisV1::Claim
                    && super::latest_revision(item).map_or(1, |(latest, ..)| latest + 1) == *revision
            }
            (EntryBodyV1::PlanAccepted { .. }, Some(member)) => {
                (!home || item.record.plan_first) && sender_accepted && active_owner(member) && entry.basis == BasisV1::Claim
            }
            (EntryBodyV1::PlanProgress { revision: Some(revision), items, .. }, Some(member)) => {
                sender_accepted && active_owner(member) && entry.basis == BasisV1::Claim
                    && (!home || self.valid_plan_progress(id, member, &sender.peer_host_ref, *revision, items))
            }
            (EntryBodyV1::PlanAdopted { revision, by_user, holds, owners }, None) => {
                from_convener && item.record.plan_first && item.record.adopted.is_none_or(|old| old < *revision)
                    && super::latest_revision(item).is_some_and(|(latest, ..)| latest == *revision)
                    && entry.basis == if *by_user { BasisV1::User } else { BasisV1::Fact }
                    && super::revision(item, *revision).is_some_and(|(proposal, problems, _)| {
                        problems.is_empty() && holds.keys().chain(owners.keys()).all(|key| proposal.tasks.iter().any(|task| &task.id == key))
                    })
            }
            (EntryBodyV1::PlanApplied { revision }, None) => home && sender_accepted && entry.basis == BasisV1::Fact
                && item.entries.iter().any(|entry| matches!(entry.body, EntryBodyV1::PlanAdopted { revision: known, .. } if known == *revision)),
            (EntryBodyV1::PlanReady { revision, task }, None) => from_convener && entry.basis == BasisV1::Fact
                && super::adoption_holds(item, *revision).is_some_and(|holds| holds.contains_key(task)),
            (EntryBodyV1::PlanAgreement { revision, task, .. }, None) => from_convener && entry.basis == BasisV1::Fact
                && super::revision(item, *revision).is_some_and(|(proposal, ..)| {
                    super::plan::independence(proposal).iter().any(|(independent, _)| &independent.id == task)
                }),
            (EntryBodyV1::PlanSubmitted { .. } | EntryBodyV1::PlanProposed { .. } | EntryBodyV1::PlanAccepted { .. }
                | EntryBodyV1::PlanProgress { .. } | EntryBodyV1::PlanAdopted { .. } | EntryBodyV1::PlanApplied { .. }
                | EntryBodyV1::PlanReady { .. } | EntryBodyV1::PlanAgreement { .. }, _) => false,
            (EntryBodyV1::Message { from, .. }, member) => {
                entry.basis == BasisV1::Claim && member == Some(from.as_str()) && active_owner(from)
            }
            (EntryBodyV1::User { action }, member) => match action {
                UserActionV1::RoleChanged { alias, .. } => {
                    member == Some(alias.as_str()) && (from_convener || active_owner(alias))
                }
                UserActionV1::GoalChanged { .. }
                | UserActionV1::Created { .. }
                | UserActionV1::Released
                | UserActionV1::ReleasedForPlanning => {
                    from_convener && member.is_none() && entry.basis == BasisV1::User
                }
                UserActionV1::Accepted { alias } => {
                    member.is_none() && owns(alias) && entry.basis == BasisV1::User
                }
                UserActionV1::MemberResumed { alias } => {
                    member == Some(alias.as_str()) && active_owner(alias)
                }
                UserActionV1::Decided { .. } => sender_accepted && entry.basis == BasisV1::User,
                _ => sender_accepted && member.is_none_or(active_owner),
            },
            (
                EntryBodyV1::Grant { alias, .. } | EntryBodyV1::FilesOutside { alias, .. },
                member,
            ) => member == Some(alias.as_str()) && active_owner(alias),
            (
                EntryBodyV1::Turn { .. } | EntryBodyV1::Summary { .. } | EntryBodyV1::Wait { .. },
                member,
            ) => member.is_some_and(active_owner),
            (_, member) => sender_accepted && member.is_none_or(active_owner),
        };
        if !valid {
            return invalid(format!(
                "{} may not write that Journal entry.",
                sender.device_label
            ));
        }

        if home {
            if let (EntryBodyV1::PlanAccepted { revision, digest }, Some(member)) =
                (&entry.body, entry.member.as_deref())
            {
                if !self.accept_plan(id, member, *revision, digest.as_deref(), false)? {
                    return Ok(false);
                }
            }
        }
        let item = self.item(id)?;
        let link = item.record.link.as_ref().expect("checked link");
        let mut status = None;
        let mut announce = None;
        match &entry.body {
            EntryBodyV1::Message { from, to, hop, .. } => {
                let status_for_entry = self.delivery_status(id, from, to, *hop)?;
                status = Some(
                    if entry.plan_notice.is_some() && entry.plan_notice != super::plan_round(item) {
                        StatusV1::Resolved
                    } else {
                        status_for_entry
                    },
                );
            }
            EntryBodyV1::Member {
                alias,
                provider,
                role,
                change: MemberChangeV1::Joined,
            } => {
                if from_convener {
                    let owner = owned_roster.map_or(&sender.peer_host_ref, |info| &info.host_ref);
                    let adds_member =
                        item.member(alias).is_none() && owner != &sender.local_host_ref;
                    if adds_member && item.record.members.len() >= MAX_MEMBERS {
                        return invalid("This collaboration is full.");
                    }
                    if let Some(info) =
                        owned_roster.filter(|info| info.host_ref != sender.local_host_ref)
                    {
                        self.accept_peer(id, info.clone(), false)?;
                    }
                    let item = self.item_mut(id)?;
                    if adds_member {
                        let member = WireMemberV1 {
                            alias: alias.clone(),
                            provider: *provider,
                            role: role.clone(),
                        };
                        item.record.members.push(member_from_wire(
                            &member,
                            Some(owner.clone()),
                            String::new(),
                        ));
                    }
                    self.save_record(id)?;
                } else if home
                    && item
                        .member(alias)
                        .is_some_and(|member| member.invite.is_some())
                {
                    let info = link
                        .peer(&sender.peer_host_ref)
                        .expect("linked sender")
                        .info
                        .clone();
                    let item = self.item_mut(id)?;
                    let member = item.member_mut(alias).expect("invited member");
                    member.invite = None;
                    let roster = EntryBodyV1::Member {
                        alias: alias.clone(),
                        provider: member.provider,
                        role: member.role.clone(),
                        change: MemberChangeV1::Joined,
                    };
                    self.accept_peer(id, info.clone(), true)?;
                    if mesh {
                        announce = Some((alias.clone(), info, roster));
                    }
                }
            }
            EntryBodyV1::Member {
                alias,
                provider,
                role,
                change: MemberChangeV1::Left,
            } => {
                let info = link
                    .peer(&sender.peer_host_ref)
                    .map(|peer| peer.info.clone());
                if from_convener {
                    let key = (id.to_owned(), alias.clone());
                    if let Some(invitation) = self.invitations.remove(&key) {
                        self.delete_invitation(&invitation);
                    }
                }
                if self
                    .item(id)?
                    .member(alias)
                    .is_some_and(|member| member.peer.is_none())
                {
                    self.end_local_member(id, alias)?;
                } else {
                    if let Some(info) = info.filter(|_| home && mesh) {
                        announce = Some((
                            alias.clone(),
                            info,
                            EntryBodyV1::Member {
                                alias: alias.clone(),
                                provider: *provider,
                                role: role.clone(),
                                change: MemberChangeV1::Left,
                            },
                        ));
                    }
                    self.drop_remote_member(id, alias, &format!("{alias} left the collaboration"))?;
                }
            }
            EntryBodyV1::User { action } => match action {
                UserActionV1::GoalChanged { goal } => {
                    self.item_mut(id)?.record.goal = goal.clone();
                    self.save_record(id)?;
                }
                UserActionV1::RoleChanged { alias, role } => {
                    if let Some(member) = self.item_mut(id)?.member_mut(alias) {
                        member.role = role.clone();
                    }
                    self.save_record(id)?;
                }
                UserActionV1::Released => {
                    self.item_mut(id)?.record.released = true;
                    self.save_record(id)?;
                }
                UserActionV1::Ended if from_convener => self.end_copy(id)?,
                _ => {}
            },
            _ => {}
        }
        let stored = EntryV1 {
            id: entry.id.clone(),
            seq: self.item(id)?.entries.last().map_or(1, |last| last.seq + 1),
            at: entry.at,
            member: entry.member.clone(),
            basis: entry.basis,
            body: entry.body.clone(),
            status,
            host: Some(sender.peer_host_ref.clone()),
            outbox: BTreeMap::new(),
            member_peer: entry.member_peer.clone(),
            plan_notice: entry.plan_notice,
        };
        self.save_entry(id, &stored)?;
        self.item_mut(id)?.entries.push(stored);
        if let Some((alias, peer, body)) = announce {
            self.append_entry(id, Some(&alias), BasisV1::Fact, body, None, Some(peer))?;
        }
        self.apply_peer_plan(id, &entry)?;
        Ok(true)
    }

    fn apply_peer_plan(&mut self, id: &str, entry: &IncomingV1) -> AppResult<()> {
        match &entry.body {
            EntryBodyV1::PlanSubmitted { proposal } => {
                if let Some(member) = entry.member.as_deref() {
                    if self
                        .item(id)?
                        .member(member)
                        .is_some_and(|member| member.peer.is_some() && member.invite.is_none())
                    {
                        self.propose(id, member, proposal.clone(), Some(&entry.id))?;
                    }
                }
            }
            EntryBodyV1::PlanAdopted { revision, .. } => {
                self.apply_plan_history(id)?;
                self.acknowledge_plan(id, *revision)?;
            }
            EntryBodyV1::PlanProposed { .. }
            | EntryBodyV1::PlanAccepted { .. }
            | EntryBodyV1::User {
                action: UserActionV1::ReleasedForPlanning,
            } => {
                self.apply_plan_history(id)?;
                self.settle_planning(id)?;
            }
            EntryBodyV1::PlanApplied { .. } | EntryBodyV1::PlanProgress { .. } => {
                self.settle_shared_work(id)?
            }
            _ => {}
        }
        Ok(())
    }

    fn accept_peer(&mut self, id: &str, info: WirePeerV1, pinned: bool) -> AppResult<()> {
        let item = self.item_mut(id)?;
        let link = item.record.link.as_mut().expect("linked collaboration");
        let host = info.host_ref.clone();
        if let Some(peer) = link
            .peers
            .iter_mut()
            .find(|peer| peer.info.host_ref == host)
        {
            if !peer.accepted && peer.info.fingerprint != info.fingerprint {
                peer.info = info;
                peer.pinned = false;
            }
            peer.accepted = true;
            peer.pinned |= pinned;
        } else {
            link.peers.push(PeerLinkV1 {
                info,
                accepted: true,
                pinned,
            });
        }
        let mut backfill = Vec::new();
        let indices: Vec<_> = item
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.host.is_none() && super::share_entry(item, entry, &host))
            .map(|(index, _)| index)
            .collect();
        for index in indices {
            let entry = &mut item.entries[index];
            if !entry.outbox.contains_key(&host) {
                entry.outbox.insert(host.clone(), OutboxV1::Pending);
                backfill.push(entry.clone());
            }
        }
        self.save_record(id)?;
        for entry in backfill {
            self.save_entry(id, &entry)?;
        }
        Ok(())
    }

    fn end_local_member(&mut self, id: &str, alias: &str) -> AppResult<()> {
        let another_local = self
            .item(id)?
            .record
            .members
            .iter()
            .any(|member| member.peer.is_none() && member.alias != alias);
        if !another_local {
            return self.end_copy(id);
        }
        self.end_grant(id, alias, GrantEndV1::CollaborationEnded)?;
        let ids: Vec<_> = self
            .item(id)?
            .entries
            .iter()
            .filter(|entry| {
                entry.addressed_to(alias)
                    && matches!(
                        entry.status,
                        Some(StatusV1::Waiting | StatusV1::Approved { .. } | StatusV1::Auto { .. })
                    )
            })
            .map(|entry| entry.id.clone())
            .collect();
        for entry in ids {
            self.set_status(id, &entry, StatusV1::Dismissed)?;
        }
        self.item_mut(id)?
            .record
            .members
            .retain(|member| member.alias != alias);
        self.save_record(id)
    }

    /// The other device's copy ends: no turn starts here any more and what
    /// waited is dismissed; the Journal stays until deleted.
    fn end_copy(&mut self, id: &str) -> AppResult<()> {
        if self.item(id)?.record.state == CollaborationStateV1::Ended {
            return Ok(());
        }
        let granted: Vec<String> = self
            .item(id)?
            .record
            .members
            .iter()
            .filter(|member| member.grant.is_some())
            .map(|member| member.alias.clone())
            .collect();
        for alias in granted {
            self.end_grant(id, &alias, GrantEndV1::CollaborationEnded)?;
        }
        let pending: Vec<String> = self
            .item(id)?
            .entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.status,
                    Some(StatusV1::Waiting)
                        | Some(StatusV1::Approved { .. })
                        | Some(StatusV1::Auto { .. })
                )
            })
            .map(|entry| entry.id.clone())
            .collect();
        for entry_id in pending {
            self.set_status(id, &entry_id, StatusV1::Dismissed)?;
        }
        self.item_mut(id)?.record.state = CollaborationStateV1::Ended;
        self.save_record(id)
    }

    /// On the invited device: its user leaves. Its members leave (the other
    /// device is told), and this copy ends.
    pub(crate) fn leave(&mut self, id: &str) -> AppResult<()> {
        let item = self.item(id)?;
        if !item
            .record
            .link
            .as_ref()
            .is_some_and(|link| !link.is_home())
        {
            return invalid("Only a collaboration another device created can be left.");
        }
        let local: Vec<(String, ProviderV1, String)> = item
            .record
            .members
            .iter()
            .filter(|member| member.peer.is_none())
            .map(|member| (member.alias.clone(), member.provider, member.role.clone()))
            .collect();
        for (alias, provider, role) in local {
            if self.item(id)?.scheduled_for(&alias) {
                return invalid(format!(
                    "{alias} has a turn running: stop it or wait for it to end first."
                ));
            }
            self.append(
                id,
                Some(&alias),
                BasisV1::User,
                EntryBodyV1::Member {
                    alias: alias.clone(),
                    provider,
                    role,
                    change: MemberChangeV1::Left,
                },
                None,
            )?;
        }
        self.end_copy(id)?;
        self.append(
            id,
            None,
            BasisV1::User,
            EntryBodyV1::User {
                action: UserActionV1::Ended,
            },
            None,
        )
        .map(|_| ())
    }

    /// The Bridge to `bridge_id` no longer carries this device's trust
    /// (Burn, the device forgotten, the Bridge paired with another key):
    /// its invitations go; a collaboration created here loses that device's
    /// members and every entry it wrote; a copy of one it created is deleted
    /// whole. Returns the tasks of turns to ask to stop.
    pub(crate) fn purge_bridge(&mut self, bridge_id: &str) -> AppResult<Vec<String>> {
        self.purge_bridge_for(bridge_id, None)
    }

    /// Ends the links over `bridge_id` to `peer` (or, with none, to every
    /// device of it): a link to another device of the same Bridge stays.
    pub(crate) fn purge_bridge_for(
        &mut self,
        bridge_id: &str,
        peer: Option<&str>,
    ) -> AppResult<Vec<String>> {
        let to_peer = |host_ref: &str| peer.is_none_or(|peer| peer == host_ref);
        let invitations: Vec<_> = self
            .invitations
            .iter()
            .filter(|(_, invitation)| {
                invitation.bridge_id == bridge_id && to_peer(&invitation.peer_host_ref)
            })
            .map(|(key, invitation)| (key.clone(), invitation.clone()))
            .collect();
        for (key, invitation) in invitations {
            self.invitations.remove(&key);
            self.delete_invitation(&invitation);
        }
        self.declines
            .retain(|decline| !(decline.bridge_id == bridge_id && to_peer(&decline.peer_host_ref)));
        if peer.is_none() {
            self.sealing_keys.borrow_mut().remove(bridge_id);
        }
        let linked: Vec<_> = self
            .items
            .values()
            .filter_map(|item| {
                let link = item.record.link.as_ref()?;
                (link.bridge_id == bridge_id).then(|| {
                    (
                        item.record.id.clone(),
                        link.peers
                            .iter()
                            .filter(|peer| to_peer(&peer.info.host_ref))
                            .map(|peer| peer.info.host_ref.clone())
                            .collect::<Vec<_>>(),
                    )
                })
            })
            .collect();
        let mut stop = Vec::new();
        for (id, peers) in linked {
            stop.extend(self.purge_collaboration_peers(&id, &peers)?);
        }
        Ok(stop)
    }

    fn purge_collaboration_peers(&mut self, id: &str, hosts: &[String]) -> AppResult<Vec<String>> {
        if hosts.is_empty() {
            return Ok(Vec::new());
        }
        let item = self.item(id)?;
        let link = item.record.link.as_ref().expect("linked collaboration");
        if link
            .convener
            .as_ref()
            .is_some_and(|host| hosts.contains(host))
        {
            let stop = item
                .record
                .members
                .iter()
                .filter_map(|member| member.auto_task.clone())
                .chain(item.entries.iter().filter_map(|entry| match &entry.status {
                    Some(StatusV1::Scheduled { task_id, .. }) => Some(task_id.clone()),
                    _ => None,
                }))
                .collect();
            self.remove_collaboration(id)?;
            return Ok(stop);
        }
        let departing: Vec<_> = link
            .peers
            .iter()
            .filter(|peer| hosts.contains(&peer.info.host_ref))
            .map(|peer| peer.info.clone())
            .collect();
        let removed: Vec<_> = item
            .record
            .members
            .iter()
            .filter_map(|member| {
                let peer = departing
                    .iter()
                    .find(|peer| member.peer.as_deref() == Some(peer.host_ref.as_str()))?;
                Some((WireMemberV1::from(member), peer.clone()))
            })
            .collect();
        let announce = link.is_home() && link.mesh;
        let item = self.item_mut(id)?;
        let link = item.record.link.as_mut().expect("linked collaboration");
        link.peers
            .retain(|peer| !hosts.contains(&peer.info.host_ref));
        if link.peers.is_empty() {
            item.record.link = None;
        }
        item.record.members.retain(|member| {
            !member
                .peer
                .as_ref()
                .is_some_and(|peer| hosts.contains(peer))
        });
        item.entries
            .retain(|entry| !entry.host.as_ref().is_some_and(|host| hosts.contains(host)));
        for entry in &mut item.entries {
            entry.outbox.retain(|host, _| !hosts.contains(host));
            if entry.status == Some(StatusV1::Elsewhere) {
                if let Some((_, peer)) = removed
                    .iter()
                    .find(|(member, _)| entry.addressed_to(&member.alias))
                {
                    entry.status = Some(StatusV1::Undeliverable {
                        reason: format!("{} is no longer linked", peer.label),
                    });
                }
            }
        }
        self.rewrite_journal(id)?;
        if announce {
            for (member, peer) in removed {
                self.append_entry(
                    id,
                    Some(&member.alias),
                    BasisV1::Fact,
                    EntryBodyV1::Member {
                        alias: member.alias.clone(),
                        provider: member.provider,
                        role: member.role,
                        change: MemberChangeV1::Left,
                    },
                    None,
                    Some(peer),
                )?;
            }
        }
        for peer in departing {
            self.attention(
                id,
                None,
                format!(
                    "The link to {} ended. Its members and the entries it wrote were removed here.",
                    peer.label
                ),
            )?;
        }
        Ok(Vec::new())
    }

    /// A guest can learn about an unpaired member from the convener.
    /// A pin that once matched is required for continued membership.
    pub(crate) fn settle_links(
        &mut self,
        pin_of: impl Fn(&str, &str) -> Option<PinV1>,
    ) -> AppResult<Vec<String>> {
        let invitations: Vec<_> = self
            .invitations
            .iter()
            .filter(|(_, invitation)| {
                !pin_of(&invitation.bridge_id, &invitation.peer_host_ref)
                    .is_some_and(|pin| pin.device_key == invitation.peer_device_key)
            })
            .map(|(key, invitation)| (key.clone(), invitation.clone()))
            .collect();
        for (key, invitation) in invitations {
            self.invitations.remove(&key);
            self.delete_invitation(&invitation);
        }
        self.declines.retain(|decline| match &decline.settles {
            SettlesV1::Decline { device_key } => pin_of(&decline.bridge_id, &decline.peer_host_ref)
                .is_some_and(|pin| pin.device_key == *device_key),
            _ => false,
        });
        let mut expired = Vec::new();
        let mut updated = Vec::new();
        for item in self.items.values_mut() {
            let Some(link) = item.record.link.as_mut() else {
                continue;
            };
            let mut missing = Vec::new();
            for peer in &mut link.peers {
                let host = &peer.info.host_ref;
                let valid = pin_of(&link.bridge_id, host)
                    .is_some_and(|pin| peer.info.matches_key(&pin.device_key));
                match (peer.pinned, valid) {
                    (true, false) => missing.push(host.clone()),
                    (false, true) => {
                        peer.pinned = true;
                        updated.push(item.record.id.clone());
                    }
                    _ => {}
                }
            }
            if !missing.is_empty() {
                expired.push((item.record.id.clone(), missing));
            }
        }
        for id in updated {
            self.save_record(&id)?;
        }
        let mut stop = Vec::new();
        for (id, hosts) in expired {
            stop.extend(self.purge_collaboration_peers(&id, &hosts)?);
        }
        Ok(stop)
    }

    /// Members of copies of collaborations created elsewhere whose folder is
    /// no longer shared with that device as it must be (`share_holds`) are
    /// paused, with the reason.
    pub(crate) fn pause_unshared(
        &mut self,
        share_holds: impl Fn(&BridgeLinkV1, &Path) -> bool,
    ) -> AppResult<()> {
        let mut pause = Vec::new();
        for item in self.items.values() {
            let Some(link) = item.record.link.as_ref().filter(|link| !link.is_home()) else {
                continue;
            };
            if item.record.state == CollaborationStateV1::Ended {
                continue;
            }
            for member in item
                .record
                .members
                .iter()
                .filter(|member| member.peer.is_none() && !member.paused)
            {
                if !share_holds(link, Path::new(&member.workspace)) {
                    pause.push((
                        item.record.id.clone(),
                        member.alias.clone(),
                        link.device_label().to_owned(),
                    ));
                }
            }
        }
        for (id, alias, label) in pause {
            if let Some(member) = self.item_mut(&id)?.member_mut(&alias) {
                member.paused = true;
            }
            self.save_record(&id)?;
            self.attention(
                &id,
                Some(&alias),
                format!("{alias} is paused: its folder is no longer shared with {label} with Sessions and Agent requests on. Share it again, then resume it."),
            )?;
        }
        Ok(())
    }

    // --- at rest -----------------------------------------------------------

    fn invitation_file(&self, invitation: &InvitationV1) -> Option<PathBuf> {
        let key = blake3::hash(
            format!(
                "{}\0{}",
                invitation.collaboration_id, invitation.member.alias
            )
            .as_bytes(),
        )
        .to_hex();
        self.paths.as_ref().map(|paths| {
            paths
                .app_data_dir
                .join("collaboration-invitations")
                .join(format!("{}.json", &key[..32]))
        })
    }

    fn save_invitation(&self, invitation: &InvitationV1) -> AppResult<()> {
        let Some(file) = self.invitation_file(invitation) else {
            return Ok(());
        };
        let json = self.seal(&invitation.bridge_id, serde_json::to_string(invitation)?)?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, json)?;
        Ok(())
    }

    fn delete_invitation(&self, invitation: &InvitationV1) {
        if let Some(file) = self.invitation_file(invitation) {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Invitations kept on disk (those whose Bridge key is gone are deleted).
    pub(super) fn load_invitations(&mut self) {
        let Some(dir) = self
            .paths
            .as_ref()
            .map(|paths| paths.app_data_dir.join("collaboration-invitations"))
        else {
            return;
        };
        let Ok(listing) = std::fs::read_dir(&dir) else {
            return;
        };
        for file in listing.flatten() {
            let opened = std::fs::read_to_string(file.path())
                .ok()
                .and_then(|json| self.open(&json))
                .and_then(|json| serde_json::from_str::<InvitationV1>(&json).ok());
            match opened {
                Some(invitation) => {
                    self.invitations.insert(
                        (
                            invitation.collaboration_id.clone(),
                            invitation.member.alias.clone(),
                        ),
                        invitation,
                    );
                }
                None if self.master_key.is_some() => {
                    let _ = std::fs::remove_file(file.path());
                }
                None => {}
            }
        }
    }

    pub(super) fn sealing_key(&self, bridge_id: &str) -> Option<[u8; 32]> {
        if let Some(key) = self.sealing_keys.borrow().get(bridge_id) {
            return *key;
        }
        let key = match (self.paths.as_ref(), self.master_key.as_ref()) {
            (Some(paths), Some(master_key)) => {
                crate::storage::bridge_sealing_key(paths, master_key, bridge_id)
                    .ok()
                    .flatten()
            }
            _ => None,
        };
        self.sealing_keys
            .borrow_mut()
            .insert(bridge_id.to_owned(), key);
        key
    }

    /// `json` sealed with the Bridge's payload key. Without paths (tests)
    /// it is kept as it is; with paths and no key, it is refused.
    pub(super) fn seal(&self, bridge_id: &str, json: String) -> AppResult<String> {
        if self.paths.is_none() {
            return Ok(json);
        }
        let key = self
            .sealing_key(bridge_id)
            .ok_or_else(|| AppError::Crypto("That Bridge's key is unavailable.".into()))?;
        let (ciphertext, nonce) = crate::crypto::encrypt_bytes(json.as_bytes(), &key)?;
        Ok(serde_json::to_string(&SealedV1 {
            sealed: bridge_id.to_owned(),
            nonce: crate::crypto::encode_nonce(&nonce),
            data: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, ciphertext),
        })?)
    }

    /// The JSON a stored record holds: itself when not sealed; opened with
    /// its Bridge's key when sealed; None when that key is gone.
    pub(super) fn open(&self, stored: &str) -> Option<String> {
        let Ok(sealed) = serde_json::from_str::<SealedV1>(stored) else {
            return Some(stored.to_owned());
        };
        let key = self.sealing_key(&sealed.sealed)?;
        let nonce = crate::crypto::decode_nonce(&sealed.nonce).ok()?;
        let data = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &sealed.data)
            .ok()?;
        let plain = crate::crypto::decrypt_bytes(&data, &key, &nonce).ok()?;
        String::from_utf8(plain).ok()
    }

    /// The label the linked device has in this collaboration.
    pub(super) fn device_of(record: &CollaborationRecordV1) -> &str {
        record
            .link
            .as_ref()
            .map_or("the other device", |link| link.device_label())
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SealedV1 {
    sealed: String,
    nonce: String,
    data: String,
}

/// Whether `workspace` is shared with the device `fingerprint` names over
/// `bridge_id` now, with Sessions and Agent requests on, or opened by that
/// device under its Full Access.
pub(crate) fn share_holds(
    paths: &crate::storage::AppPaths,
    bridge_id: &str,
    fingerprint: &str,
    workspace: &Path,
) -> bool {
    let now = crate::storage::now_ts();
    let shared =
        crate::session_read_access::bridge_shares(paths, bridge_id, now).is_ok_and(|shares| {
            shares.iter().any(|share| {
                share.state == crate::session_read_access::SessionReadGrantStateV1::Active
                    && share.device_fingerprint == fingerprint
                    && share.read_sessions
                    && share.agent_requests
                    && Path::new(&share.workspace) == workspace
            })
        });
    shared
        || crate::full_access::active_grants(paths).is_ok_and(|grants| {
            grants.iter().any(|grant| {
                grant.bridge_id == bridge_id
                    && grant
                        .folders
                        .iter()
                        .any(|folder| Path::new(folder) == workspace)
            })
        })
}

/// The device fingerprint for a pinned key (`peer_device_key`, encoded).
pub(crate) fn fingerprint_of(device_key: &str) -> Option<String> {
    let key = crate::crypto::decode_key(device_key).ok()?;
    Some(crate::device_identity::fingerprint(&key))
}

// --- runtime glue ----------------------------------------------------------

use std::sync::{atomic::Ordering, Arc};

use crate::host_identity::HostSessionBinding;
use crate::host_runtime::HostRuntime;

/// How long a send may wait out the receiver's rate limit.
const SEND_PATIENCE: std::time::Duration = std::time::Duration::from_secs(4);

/// The pin of `peer` in `bridge_id`, or of the Bridge's only peer when none
/// is named.
fn pin_of(paths: &crate::storage::AppPaths, bridge_id: &str, peer: Option<&str>) -> Option<PinV1> {
    crate::storage::bridge_peer_pin(paths, bridge_id, peer)
        .ok()
        .flatten()
        .map(|pin| PinV1 {
            peer_host_ref: pin.peer_host_ref,
            device_key: crate::crypto::encode_key(&pin.peer_device_public_key),
        })
}

/// The label this device's user knows the device by: as trusted, as paired
/// by code, as the Bridge shows its peer, or as the Bridge names it.
pub(crate) fn device_label(
    paths: &crate::storage::AppPaths,
    bridge_id: &str,
    fingerprint: &str,
) -> String {
    // The pin of the device this fingerprint names, among the Bridge's peers.
    let pin = crate::storage::bridge_peer_pins(paths, bridge_id)
        .ok()
        .and_then(|pins| {
            pins.into_iter().find(|pin| {
                crate::device_identity::fingerprint(&pin.peer_device_public_key) == fingerprint
            })
        });
    crate::storage::list_trusted_devices(paths)
        .ok()
        .and_then(|devices| {
            devices
                .into_iter()
                .find(|device| device.fingerprint == fingerprint)
                .map(|device| device.label)
        })
        .or_else(|| {
            let pin = pin.as_ref()?;
            crate::storage::known_device(paths, &pin.peer_device_public_key)
                .ok()
                .flatten()
                .map(|device| device.label)
        })
        .or_else(|| {
            let pin = pin.as_ref()?;
            crate::storage::list_bridge_peer_endpoints(paths, bridge_id)
                .ok()?
                .into_iter()
                .find(|peer| peer.logical_host_ref.as_deref() == Some(pin.peer_host_ref.as_str()))
                .and_then(|peer| peer.display_name)
        })
        .or_else(|| {
            crate::storage::get_room_by_id(paths, bridge_id)
                .ok()
                .and_then(|room| room.peer_device_name)
        })
        .filter(|label| {
            !label.trim().is_empty()
                && label.chars().count() <= 64
                && !label.chars().any(char::is_control)
        })
        .unwrap_or_else(|| "the other device".into())
}

/// The link a new invitation over `bridge_id` makes: the Bridge must be
/// paired with a device by code.
pub(crate) fn link_for(
    paths: &crate::storage::AppPaths,
    bridge_id: &str,
    host: Option<&str>,
) -> AppResult<BridgeLinkV1> {
    let pin = crate::storage::bridge_peer_pin(paths, bridge_id, host)?.ok_or_else(|| {
        AppError::InvalidInput("That device is not paired on this Bridge.".into())
    })?;
    let fingerprint = crate::device_identity::fingerprint(&pin.peer_device_public_key);
    Ok(BridgeLinkV1 {
        bridge_id: bridge_id.to_owned(),
        convener: None,
        mesh: crate::storage::bridge_peer_pins(paths, bridge_id)?.len() > 1,
        peers: vec![PeerLinkV1 {
            info: WirePeerV1 {
                host_ref: pin.peer_host_ref,
                label: device_label(paths, bridge_id, &fingerprint),
                fingerprint,
            },
            accepted: false,
            pinned: true,
        }],
    })
}

/// Ends links whose pin changed, and stops the turns that ran under them.
pub(crate) fn settle(runtime: &HostRuntime) {
    let stop = runtime
        .collaborations
        .lock()
        .settle_links(|bridge_id, peer| pin_of(&runtime.paths, bridge_id, Some(peer)))
        .unwrap_or_default();
    stop_turns(runtime, &stop);
}

fn stop_turns(runtime: &HostRuntime, task_ids: &[String]) {
    if !task_ids.is_empty() {
        runtime
            .native_agents
            .lock()
            .stop_tasks_with_code(task_ids, LINK_ENDED_CODE);
    }
}

/// One device of `bridge_id` left, was forgotten or paired anew, while the
/// Bridge keeps others: only links to that device end.
pub(crate) fn purge_peer(
    runtime: &HostRuntime,
    bridge_id: &str,
    peer_host_ref: &str,
) -> AppResult<()> {
    let stop = runtime
        .collaborations
        .lock()
        .purge_bridge_for(bridge_id, Some(peer_host_ref))?;
    stop_turns(runtime, &stop);
    Ok(())
}

/// Burn of `bridge_id` (from `purge_bridge_runtime_authority`).
pub(crate) fn purge(runtime: &HostRuntime, bridge_id: &str) -> AppResult<()> {
    let stop = runtime.collaborations.lock().purge_bridge(bridge_id)?;
    stop_turns(runtime, &stop);
    Ok(())
}

/// Pauses members whose folder is no longer shared as it must be.
pub(crate) fn pause_unshared(runtime: &HostRuntime) {
    let paths = runtime.paths.clone();
    let _ = runtime
        .collaborations
        .lock()
        .pause_unshared(|link, workspace| {
            link.convener
                .as_deref()
                .and_then(|host| link.peer(host))
                .is_some_and(|peer| {
                    share_holds(&paths, &link.bridge_id, &peer.info.fingerprint, workspace)
                })
        });
}

/// Sends what waits in the outbox, soon, off the caller's thread.
pub(crate) fn sync_soon(runtime: &Arc<HostRuntime>) {
    let state = runtime.clone();
    runtime.spawn(async move { sync(state).await });
}

/// One outbox pass: for each device reachable now, prove this device's
/// identity over the current session, then send in order; the first failure
/// leaves the rest of that device's items for the next pass.
pub(crate) async fn sync(runtime: Arc<HostRuntime>) {
    // One pass at a time on this Host; the next tick catches up.
    let syncing = runtime.collaborations.lock().syncing.clone();
    if syncing.swap(true, Ordering::AcqRel) {
        return;
    }
    settle(&runtime);
    let outgoing = runtime
        .collaborations
        .lock()
        .outgoing(runtime.local_host_ref.as_str());
    let mut sessions: HashMap<(String, String), Option<HostSessionBinding>> = HashMap::new();
    for item in outgoing {
        let route = (item.bridge_id.clone(), item.peer_host_ref.clone());
        let allowed = {
            let service = runtime.collaborations.lock();
            service.matches_destination(&runtime.paths, &item)
        };
        if !allowed {
            continue;
        }
        if !sessions.contains_key(&route) {
            let session = match crate::host_identity::HostRef::parse_peer(
                item.peer_host_ref.clone(),
                &runtime.local_host_ref,
            ) {
                Ok(target) => runtime
                    .resolve_current_remote_host_session(&item.bridge_id, &target)
                    .await
                    .ok(),
                Err(_) => None,
            };
            let binding = match session {
                Some(session) => crate::commands::present_device_identity_over(
                    runtime.clone(),
                    session.binding(),
                )
                .await
                .ok()
                .map(|()| session.binding().clone()),
                None => None,
            };
            sessions.insert(route.clone(), binding);
        }
        let Some(binding) = sessions.get(&route).cloned().flatten() else {
            continue;
        };
        let settled = match send_one(&runtime, &binding, &item).await {
            Sent::Kept => {
                let _ = runtime.collaborations.lock().delivered(&item);
                true
            }
            // A batch the device did not keep whole: each entry again on its
            // own, so each receipt settles exactly one entry.
            Sent::PartlyKept if item.entry_count() > 1 => {
                let mut all = true;
                for single in item.singles() {
                    match send_one(&runtime, &binding, &single).await {
                        Sent::Kept => {
                            let _ = runtime.collaborations.lock().delivered(&single);
                        }
                        Sent::PartlyKept => {
                            let _ = runtime.collaborations.lock().refused(&single);
                        }
                        Sent::Refused | Sent::Failed => {
                            all = false;
                            break;
                        }
                    }
                }
                all
            }
            Sent::PartlyKept => {
                let _ = runtime.collaborations.lock().refused(&item);
                true
            }
            Sent::Refused => {
                let _ = runtime.collaborations.lock().refused_offer(&item);
                true
            }
            Sent::Failed => false,
        };
        if !settled {
            // Order matters within a device: the rest wait.
            sessions.insert(route, None);
        }
    }
    syncing.store(false, Ordering::Release);
}

/// What one send settled.
enum Sent {
    /// The receipt says the device kept everything the event carried.
    Kept,
    /// The receipt says it kept only part (or, for one entry, none).
    PartlyKept,
    /// The device refused an invitation or a decline before acting on it.
    /// It is offered again on a later pass, but no longer holds back what
    /// follows it for that device. Journal entries never end this way.
    Refused,
    /// Not delivered, or not known to be: it stays in the outbox.
    Failed,
}

async fn send_one(
    runtime: &Arc<HostRuntime>,
    binding: &HostSessionBinding,
    item: &OutgoingV1,
) -> Sent {
    if binding.peer_host_ref.as_str() != item.peer_host_ref {
        return Sent::Failed;
    }
    let sent = async {
        let context = crate::room_control::room_control_session_context_for_peer(
            runtime,
            &binding.bridge_id,
            &binding.peer_route_ref,
        )?;
        crate::room_control::send_room_control_event_with_backpressure(
            runtime.clone(),
            &binding.bridge_id,
            || {
                if !runtime
                    .collaborations
                    .lock()
                    .matches_destination(&runtime.paths, item)
                {
                    return invalid("That Journal delivery is no longer pending for this device.");
                }
                crate::room_control::native_agent_event(item.kind, item.payload.clone(), &context)
            },
            Some(crate::room_control::selected_peer_route(
                &binding.bridge_id,
                &binding.peer_route_ref,
            )),
            SEND_PATIENCE,
        )
        .await
    }
    .await;
    match sent {
        Ok(_) => Sent::Kept,
        Err(error)
            if crate::room_control::delivery_failure(&error)
                == crate::room_control::ControlDeliveryFailureV1::PartlyKept =>
        {
            Sent::PartlyKept
        }
        Err(error)
            if crate::room_control::delivery_failure(&error)
                == crate::room_control::ControlDeliveryFailureV1::Refused
                && !matches!(item.settles, SettlesV1::Entries { .. }) =>
        {
            Sent::Refused
        }
        Err(_) => Sent::Failed,
    }
}

/// Why a received event was refused.
#[derive(Debug)]
pub(crate) enum RefusedV1 {
    /// The device did not prove the key the Bridge pinned in this session.
    Identity,
    Invalid(String),
}

/// A `native_agent.collab_member` or `native_agent.collab_entries` event
/// that arrived on exactly `binding`. Stored (or refused) before the
/// transport receipt is sent; what it makes possible starts afterwards.
/// `Ok(true)` when this device kept everything the event carried;
/// `Ok(false)` when it refused part of a batch (and kept the rest).
pub(crate) fn receive(
    runtime: &Arc<HostRuntime>,
    kind: &str,
    payload: Value,
    binding: &HostSessionBinding,
) -> Result<bool, RefusedV1> {
    let device = crate::host_runtime::verified_peer_device_for(runtime, binding)
        .ok_or(RefusedV1::Identity)?;
    let pin = pin_of(
        &runtime.paths,
        &binding.bridge_id,
        Some(binding.peer_host_ref.as_str()),
    )
    .ok_or(RefusedV1::Identity)?;
    let device_key = crate::crypto::encode_key(&device.public_key);
    if pin.device_key != device_key
        || pin.peer_host_ref != binding.peer_host_ref.as_str()
        || device.binding.bridge_id != binding.bridge_id
    {
        return Err(RefusedV1::Identity);
    }
    settle(runtime);
    let sender = SenderV1 {
        local_host_ref: binding.local_host_ref.as_str().to_owned(),
        bridge_id: binding.bridge_id.clone(),
        peer_host_ref: binding.peer_host_ref.as_str().to_owned(),
        device_label: device_label(&runtime.paths, &binding.bridge_id, &device.fingerprint),
        display_fingerprint: crate::device_identity::display_fingerprint(&device.fingerprint),
        device_key,
    };
    let refused = |error: AppError| RefusedV1::Invalid(error.message());
    match kind {
        COLLAB_MEMBER_KIND => {
            let payload: CollabMemberPayloadV1 = serde_json::from_value(payload)
                .map_err(|_| RefusedV1::Invalid("Invalid collaboration invitation.".into()))?;
            match payload.op {
                MemberOpV1::Invite => {
                    let scope_ref = payload.scope_ref.clone().unwrap_or_default();
                    let now = crate::storage::now_ts();
                    // Only a folder this device shares with that one, with
                    // Sessions and Agent requests on (or one it opened under
                    // Full Access here).
                    let workspace = crate::session_read_access::agent_request_scopes(&runtime.paths, &device, binding, now, true)
                        .map_err(refused)?
                        .into_iter()
                        .find(|(scope, _)| *scope == scope_ref)
                        .map(|(_, workspace)| workspace)
                        .ok_or_else(|| {
                            RefusedV1::Invalid("That folder is not shared with that device with Sessions and Agent requests on.".into())
                        })?;
                    runtime
                        .collaborations
                        .lock()
                        .receive_invitation(&sender, payload, &workspace)
                        .map(|()| true)
                        .map_err(refused)
                }
                MemberOpV1::Decline => runtime
                    .collaborations
                    .lock()
                    .receive_decline(&sender, payload)
                    .map(|()| true)
                    .map_err(refused),
            }
        }
        COLLAB_ENTRIES_KIND => {
            let payload: CollabEntriesPayloadV1 = serde_json::from_value(payload)
                .map_err(|_| RefusedV1::Invalid("Invalid collaboration entries.".into()))?;
            runtime
                .collaborations
                .lock()
                .receive_entries(&sender, payload)
                .map(|refused| refused == 0)
                .map_err(refused)
        }
        _ => Err(RefusedV1::Invalid("Unknown collaboration event.".into())),
    }
}

/// An invitation as this device's user sees it: the folder by its name.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InvitationViewV1 {
    pub(crate) collaboration_id: String,
    pub(crate) bridge_id: String,
    pub(crate) device_label: String,
    pub(crate) display_fingerprint: String,
    pub(crate) name: String,
    pub(crate) goal: String,
    pub(crate) members: Vec<WireMemberV1>,
    pub(crate) peers: Vec<WirePeerV1>,
    pub(crate) member: WireMemberV1,
    /// The folder here (this device's own).
    pub(crate) workspace: String,
    pub(crate) received_at: i64,
}

impl From<&InvitationV1> for InvitationViewV1 {
    fn from(invitation: &InvitationV1) -> Self {
        Self {
            collaboration_id: invitation.collaboration_id.clone(),
            bridge_id: invitation.bridge_id.clone(),
            device_label: invitation.device_label.clone(),
            display_fingerprint: invitation.display_fingerprint.clone(),
            name: invitation.name.clone(),
            goal: invitation.goal.clone(),
            members: invitation.members.clone(),
            peers: invitation
                .mesh
                .as_ref()
                .map(|mesh| mesh.peers.clone())
                .unwrap_or_default(),
            member: invitation.member.clone(),
            workspace: invitation.workspace.clone(),
            received_at: invitation.received_at,
        }
    }
}

/// This device's user answers an invitation (a local command only).
pub(crate) fn answer(
    runtime: &Arc<HostRuntime>,
    collaboration_id: &str,
    alias: &str,
    accept: bool,
) -> AppResult<()> {
    settle(runtime);
    let invitation = runtime
        .collaborations
        .lock()
        .invitations()
        .into_iter()
        .find(|invitation| {
            invitation.collaboration_id == collaboration_id && invitation.member.alias == alias
        });
    let Some(invitation) = invitation else {
        return invalid("That invitation is no longer here.");
    };
    let pin = pin_of(
        &runtime.paths,
        &invitation.bridge_id,
        Some(&invitation.peer_host_ref),
    );
    let holds = fingerprint_of(&invitation.peer_device_key).is_some_and(|fingerprint| {
        share_holds(
            &runtime.paths,
            &invitation.bridge_id,
            &fingerprint,
            Path::new(&invitation.workspace),
        )
    });
    runtime
        .collaborations
        .lock()
        .answer_invitation(collaboration_id, alias, accept, pin, holds)?;
    sync_soon(runtime);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_prepared_journal_batch_cannot_send_after_its_peer_loses_membership() {
        use crate::{host_identity::HostRef, models::LocalRole, storage};
        let root =
            std::env::temp_dir().join(format!("pastey-queued-journal-{}", uuid::Uuid::new_v4()));
        let paths = storage::AppPaths::new(root.join("app"), root.join("logs"));
        paths.ensure_directories().unwrap();
        storage::init_database(&paths).unwrap();
        let room = storage::create_room(
            &paths,
            &[3; 32],
            "12345678",
            15,
            LocalRole::Creator,
            None,
            None,
        )
        .unwrap();
        let host = HostRef::from_device_id("guest").unwrap();
        storage::pin_bridge_peer(&paths, &room.id, host.as_str(), &[19; 32]).unwrap();
        let workspace = root.join("project");
        std::fs::create_dir(&workspace).unwrap();
        let mut service = CollaborationServiceV1::new(None).unwrap();
        let id = service
            .create(
                "Queued receipt",
                "",
                vec![super::super::MemberInputV1 {
                    alias: "alpha".into(),
                    provider: ProviderV1::Codex,
                    workspace: workspace.to_string_lossy().into_owned(),
                    role: String::new(),
                    options: Default::default(),
                }],
            )
            .unwrap();
        let link = link_for(&paths, &room.id, Some(host.as_str())).unwrap();
        let info = link.peers[0].info.clone();
        service
            .invite_member(
                &id,
                link,
                RemoteMemberInputV1 {
                    alias: "beta".into(),
                    provider: ProviderV1::Codex,
                    role: String::new(),
                    scope_ref: "scope:test".into(),
                },
                None,
            )
            .unwrap();
        service
            .item_mut(&id)
            .unwrap()
            .member_mut("beta")
            .unwrap()
            .invite = None;
        service.accept_peer(&id, info, true).unwrap();
        service
            .user_message(&id, "beta", "Pending for beta")
            .unwrap();
        let snapshot = service
            .outgoing("local")
            .into_iter()
            .find(|item| item.kind == COLLAB_ENTRIES_KIND)
            .unwrap();
        assert!(service.matches_destination(&paths, &snapshot));

        service
            .withdraw_remote_member(&id, "beta", host.as_str())
            .unwrap();
        assert!(
            storage::bridge_peer_pin(&paths, &room.id, Some(host.as_str()))
                .unwrap()
                .is_some()
        );
        assert!(!service.matches_destination(&paths, &snapshot));
        let withdrawal = service
            .outgoing("local")
            .into_iter()
            .find(|item| item.kind == COLLAB_ENTRIES_KIND)
            .unwrap();
        assert!(service.matches_destination(&paths, &withdrawal));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn old_m4_records_and_receipts_keep_their_peer() {
        let key = crate::crypto::encode_key(&[31; 32]);
        let record = read_record(&json!({
            "schemaVersion": "pastey-collaboration-v1",
            "id": "collaboration:legacy", "name": "Legacy", "goal": "",
            "state": "active", "createdAt": 1,
            "members": [
                {"alias": "here", "provider": "codex", "workspace": "/local", "role": ""},
                {"alias": "there", "provider": "codex", "workspace": "", "role": "", "remote": true},
            ],
            "link": {"bridgeId": "old", "peerHostRef": "their-host", "peerDeviceKey": key,
                "deviceLabel": "Old peer", "home": false, "accepted": true},
        }).to_string()).unwrap();
        let link = record.link.as_ref().unwrap();
        assert_eq!(link.convener.as_deref(), Some("their-host"));
        assert!(link.peers[0].info.matches_key(&key));
        assert_eq!(record.members[0].peer, None);
        assert_eq!(record.members[1].peer.as_deref(), Some("their-host"));
        assert!(record.released);

        let stored = read_stored_entry(&json!({
            "id": "entry:old", "seq": 1, "at": 2, "basis": "user",
            "body": {"type": "message", "from": "user", "to": "there", "body": "Keep this", "hop": 0},
            "outbox": {"state": "delivered", "at": 3},
        }).to_string(), Some(link)).unwrap();
        assert_eq!(
            stored.outbox.get("their-host"),
            Some(&OutboxV1::Delivered { at: 3 })
        );
    }
}
