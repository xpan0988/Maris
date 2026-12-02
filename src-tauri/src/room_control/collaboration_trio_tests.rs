//! Stage C over the production room router, with isolated Host data and
//! local scheduler plans. No provider turn can start in these fixtures.

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::collaboration::{
    readiness::MemberReadinessV1,
    remote::{self, OutboxV1, RemoteMemberInputV1, COLLAB_ENTRIES_KIND, COLLAB_MEMBER_KIND},
    CollaborationStateV1, CollaborationViewV1, EntryBodyV1, EntryV1, MemberInputV1, ProviderV1,
};
use crate::{session_read_access, storage};

use super::{
    multi_peer_tests::{device_key, RuntimeTrioV1},
    runtime_pair_tests::{introduce, PairHostV1, ROOM},
};

struct CollaborationTrio {
    trio: RuntimeTrioV1,
    id: String,
    b_share: String,
}

async fn share(guest: &PairHostV1, home: &PairHostV1, workspace: &Path) -> String {
    let session = home
        .runtime
        .resolve_current_remote_host_session(ROOM, &guest.host_ref())
        .await
        .unwrap();
    crate::commands::present_device_identity_over(home.runtime.clone(), session.binding())
        .await
        .unwrap();
    let seen = crate::host_runtime::current_verified_peer_devices(&guest.runtime);
    let home = seen
        .iter()
        .find(|device| device.binding.peer_host_ref == home.host_ref())
        .unwrap();
    crate::device_trust::trust_seen_device(
        &guest.runtime.paths,
        &seen,
        &home.fingerprint,
        "Convener",
    )
    .unwrap();
    session_read_access::share_with_bridge(
        &guest.runtime.paths,
        &guest.host_ref(),
        &seen,
        &session_read_access::ShareWorkspaceV1 {
            room_id: ROOM.into(),
            device_fingerprint: Some(home.fingerprint.clone()),
            workspace_path: workspace.to_string_lossy().into_owned(),
            duration_hours: 24,
            read_sessions: true,
            share_excerpts: false,
            agent_requests: true,
        },
        storage::now_ts(),
    )
    .unwrap()
    .grant_id
}

impl CollaborationTrio {
    async fn invite(direct: bool) -> Self {
        let trio = RuntimeTrioV1::new().await;
        for host in [&trio.a, &trio.b, &trio.c] {
            host.runtime
                .native_agents
                .lock()
                .use_codex_for_test(Path::new("/usr/bin/false"));
        }
        if !direct {
            for (local, other) in [(&trio.b, &trio.c), (&trio.c, &trio.b)] {
                assert!(storage::remove_departed_bridge_peer(
                    &local.runtime.paths,
                    ROOM,
                    &other.route_ref()
                )
                .unwrap());
            }
        }

        let local = trio.root.join("project-a");
        let first = trio.root.join("project-b");
        let second = trio.root.join("project-c");
        for folder in [&local, &first, &second] {
            std::fs::create_dir(folder).unwrap();
        }
        let b_share = share(&trio.b, &trio.a, &first.canonicalize().unwrap()).await;
        share(&trio.c, &trio.a, &second.canonicalize().unwrap()).await;
        let id = trio
            .a
            .runtime
            .collaborations
            .lock()
            .create(
                "One collaboration",
                "Review the same design",
                vec![MemberInputV1 {
                    alias: "alpha".into(),
                    provider: ProviderV1::Codex,
                    workspace: local.to_string_lossy().into_owned(),
                    role: "convener's member".into(),
                    options: Default::default(),
                }],
            )
            .unwrap();
        for (peer, alias, folder) in [(&trio.b, "beta", first), (&trio.c, "gamma", second)] {
            let link =
                remote::link_for(&trio.a.runtime.paths, ROOM, Some(peer.host_ref().as_str()))
                    .unwrap();
            trio.a
                .runtime
                .collaborations
                .lock()
                .invite_member(
                    &id,
                    link,
                    RemoteMemberInputV1 {
                        alias: alias.into(),
                        provider: ProviderV1::Codex,
                        role: String::new(),
                        scope_ref: session_read_access::scope_ref(
                            ROOM,
                            &folder.canonicalize().unwrap().to_string_lossy(),
                        ),
                    },
                    (alias == "beta").then_some("first for beta"),
                )
                .unwrap();
        }
        Self { trio, id, b_share }
    }

    fn view(&self, host: &PairHostV1) -> CollaborationViewV1 {
        host.runtime
            .collaborations
            .lock()
            .view(&self.id, |_| Default::default())
            .unwrap()
    }

    fn entry(&self, host: &PairHostV1, id: &str) -> Option<EntryV1> {
        self.view(host)
            .entries
            .into_iter()
            .find(|entry| entry.id == id)
    }

    async fn until(&self, expected: &str, settled: impl Fn() -> bool) {
        for _ in 0..50 {
            if settled() {
                return;
            }
            for host in [&self.trio.a, &self.trio.b, &self.trio.c] {
                remote::sync(host.runtime.clone()).await;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(settled(), "{expected}");
    }

    async fn accept(&self) {
        self.until("both invitations arrived", || {
            [&self.trio.b, &self.trio.c]
                .iter()
                .all(|host| host.runtime.collaborations.lock().invitations().len() == 1)
        })
        .await;
        for (host, alias) in [(&self.trio.b, "beta"), (&self.trio.c, "gamma")] {
            remote::answer(&host.runtime, &self.id, alias, true).unwrap();
        }
        self.until("all three copies know all three members", || {
            [&self.trio.a, &self.trio.b, &self.trio.c]
                .iter()
                .all(|host| {
                    let view = self.view(host);
                    view.summary.members.len() == 3
                        && view
                            .summary
                            .members
                            .iter()
                            .all(|member| member.member.invite.is_none())
                })
        })
        .await;
    }

    fn message(&self, author: &PairHostV1, to: &str, text: &str) -> EntryV1 {
        let mut service = author.runtime.collaborations.lock();
        service.user_message(&self.id, to, text).unwrap();
        service
            .view(&self.id, |_| Default::default())
            .unwrap()
            .entries
            .pop()
            .unwrap()
    }

    fn batch(&self, entry: Value) -> Value {
        json!({
            "schemaVersion": "pastey-collaboration-wire-v1",
            "requestId": uuid::Uuid::new_v4().to_string(),
            "collaborationId": self.id,
            "entries": [entry],
        })
    }

    fn release(&self) {
        let ready: Vec<_> = ["alpha", "beta", "gamma"]
            .into_iter()
            .map(|alias| MemberReadinessV1 {
                alias: alias.into(),
                provider: ProviderV1::Codex,
                ready: true,
                checks: Vec::new(),
                facts: Vec::new(),
            })
            .collect();
        self.trio
            .a
            .runtime
            .collaborations
            .lock()
            .release(&self.id, &ready, false)
            .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_roster_and_journal_across_three_hosts_with_per_peer_receipts() {
    let test = CollaborationTrio::invite(true).await;
    test.accept().await;
    let CollaborationTrio { trio, .. } = &test;
    let messages = [
        (&trio.a, test.message(&trio.a, "beta", "from Alpha's user")),
        (&trio.b, test.message(&trio.b, "gamma", "from Beta's user")),
        (&trio.c, test.message(&trio.c, "alpha", "from Gamma's user")),
    ];
    test.until("all entries were delivered directly to both peers", || {
        messages.iter().all(|(host, entry)| {
            test.entry(host, &entry.id).is_some_and(|saved| {
                saved.outbox.len() == 2
                    && saved
                        .outbox
                        .values()
                        .all(|receipt| matches!(receipt, OutboxV1::Delivered { .. }))
            })
        })
    })
    .await;
    for local in [&trio.a, &trio.b, &trio.c] {
        let view = test.view(local);
        for (author, entry) in &messages {
            let copies: Vec<_> = view
                .entries
                .iter()
                .filter(|candidate| candidate.id == entry.id)
                .collect();
            assert_eq!(copies.len(), 1);
            let source = author.host_ref();
            assert_eq!(
                copies[0].host.as_deref(),
                (author.name != local.name).then(|| source.as_str())
            );
        }
        for (alias, owner) in [("alpha", &trio.a), ("beta", &trio.b), ("gamma", &trio.c)] {
            let source = owner.host_ref();
            let member = view
                .summary
                .members
                .iter()
                .find(|member| member.member.alias == alias)
                .unwrap();
            assert_eq!(
                member.member.peer.as_deref(),
                (owner.name != local.name).then(|| source.as_str())
            );
        }
    }

    let gamma = messages[2].1.clone();
    let original = remote::wire_entry(&gamma).unwrap();
    trio.send_native(
        &trio.c,
        &trio.a,
        COLLAB_ENTRIES_KIND,
        test.batch(original.clone()),
    )
    .await
    .unwrap();
    assert!(trio
        .send_native(&trio.b, &trio.a, COLLAB_ENTRIES_KIND, test.batch(original))
        .await
        .is_err());
    let forged = json!({
        "id": format!("entry:{}", uuid::Uuid::new_v4()), "at": storage::now_ts(),
        "member": "gamma", "basis": "claim",
        "body": { "type": "message", "from": "gamma", "to": "alpha", "body": "forged", "hop": 0 },
    });
    assert!(trio
        .send_native(&trio.b, &trio.a, COLLAB_ENTRIES_KIND, test.batch(forged))
        .await
        .is_err());
    assert_eq!(
        test.view(&trio.a)
            .entries
            .iter()
            .filter(|entry| entry.id == gamma.id)
            .count(),
        1
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unpaired_participants_wait_for_direct_pairing_without_a_journal_relay() {
    let test = CollaborationTrio::invite(false).await;
    test.accept().await;
    let CollaborationTrio { trio, .. } = &test;
    let message = test.message(&trio.b, "gamma", "direct to gamma only after pairing");
    test.until("A stored B's entry", || {
        test.entry(&trio.a, &message.id).is_some()
    })
    .await;
    assert!(test.entry(&trio.c, &message.id).is_none());
    let b = test.entry(&trio.b, &message.id).unwrap();
    assert_eq!(
        b.outbox.get(trio.c.host_ref().as_str()),
        Some(&OutboxV1::Pending)
    );
    assert!(test.entry(&trio.a, &message.id).unwrap().outbox.is_empty());

    for (local, peer) in [(&trio.b, &trio.c), (&trio.c, &trio.b)] {
        introduce(local, peer);
        storage::pin_bridge_peer(
            &local.runtime.paths,
            ROOM,
            peer.host_ref().as_str(),
            &device_key(peer),
        )
        .unwrap();
    }
    test.until("C received B's entry after the direct pairing", || {
        test.entry(&trio.c, &message.id).is_some()
    })
    .await;
    assert_eq!(
        test.entry(&trio.c, &message.id).unwrap().host.as_deref(),
        Some(trio.b.host_ref().as_str())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_approval_waits_for_the_conveners_release_and_share_revocation_is_local() {
    let test = CollaborationTrio::invite(true).await;
    test.accept().await;
    let CollaborationTrio { trio, .. } = &test;
    test.until("beta has its first message", || test.view(&trio.b).entries.iter().any(|entry|
        matches!(&entry.body, EntryBodyV1::Message { to, body, .. } if to == "beta" && body == "first for beta"))).await;
    let first = test.view(&trio.b).entries.into_iter().find(|entry|
        matches!(&entry.body, EntryBodyV1::Message { body, .. } if body == "first for beta")).unwrap();
    {
        let mut guest = trio.b.runtime.collaborations.lock();
        guest.approve(&test.id, &[first.id]).unwrap();
        assert!(guest.plan_starts(|_| false).is_empty());
        assert!(guest.release(&test.id, &[], false).is_err());
        guest
            .set_state(&test.id, CollaborationStateV1::Paused)
            .unwrap();
    }
    let release = json!({
        "id": format!("entry:{}", uuid::Uuid::new_v4()), "at": storage::now_ts(),
        "basis": "user", "body": {"type": "user", "action": {"type": "released"} },
    });
    assert!(trio
        .send_native(&trio.c, &trio.b, COLLAB_ENTRIES_KIND, test.batch(release))
        .await
        .is_err());
    assert!(!test.view(&trio.b).summary.released);
    test.release();
    test.until("both guests received the convener's release", || {
        [&trio.b, &trio.c]
            .iter()
            .all(|host| test.view(host).summary.released)
    })
    .await;
    let mut guest = trio.b.runtime.collaborations.lock();
    guest
        .set_state(&test.id, CollaborationStateV1::Active)
        .unwrap();
    assert_eq!(
        guest
            .plan_starts(|_| false)
            .first()
            .map(|plan| plan.alias.as_str()),
        Some("beta")
    );
    guest
        .set_state(&test.id, CollaborationStateV1::Paused)
        .unwrap();
    drop(guest);
    session_read_access::stop_sharing(&trio.b.runtime.paths, &test.b_share).unwrap();
    remote::pause_unshared(&trio.b.runtime);
    assert!(
        test.view(&trio.b)
            .summary
            .members
            .iter()
            .find(|member| member.member.alias == "beta")
            .unwrap()
            .member
            .paused
    );
    assert!(
        !test
            .view(&trio.c)
            .summary
            .members
            .iter()
            .find(|member| member.member.alias == "gamma")
            .unwrap()
            .member
            .paused
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_departure_removes_its_own_journal_and_the_conveners_burn_ends_guests() {
    let test = CollaborationTrio::invite(true).await;
    test.accept().await;
    let CollaborationTrio { trio, .. } = &test;
    let b = test.message(&trio.b, "alpha", "B stays");
    let c = test.message(&trio.c, "alpha", "C goes");
    test.until("A and B received C's entry", || {
        [&trio.a, &trio.b]
            .iter()
            .all(|host| test.entry(host, &c.id).is_some())
    })
    .await;
    assert!(
        crate::commands::burn_room_and_notify(trio.c.runtime.clone(), ROOM)
            .await
            .unwrap()
    );
    for host in [&trio.a, &trio.b] {
        assert!(test.entry(host, &c.id).is_none());
        assert!(test
            .view(host)
            .summary
            .members
            .iter()
            .all(|member| member.member.alias != "gamma"));
    }
    assert!(test.entry(&trio.a, &b.id).is_some());
    assert!(trio
        .c
        .runtime
        .collaborations
        .lock()
        .view(&test.id, |_| Default::default())
        .is_err());
    assert!(
        crate::commands::burn_room_and_notify(trio.a.runtime.clone(), ROOM)
            .await
            .unwrap()
    );
    assert!(trio
        .b
        .runtime
        .collaborations
        .lock()
        .view(&test.id, |_| Default::default())
        .is_err());

    drop(test);
    let other = CollaborationTrio::invite(true).await;
    other.accept().await;
    assert!(
        crate::commands::burn_room_and_notify(other.trio.a.runtime.clone(), ROOM)
            .await
            .unwrap()
    );
    for guest in [&other.trio.b, &other.trio.c] {
        assert!(guest
            .runtime
            .collaborations
            .lock()
            .view(&other.id, |_| Default::default())
            .is_err());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn older_invitation_decoder_refuses_multi_peer_metadata() {
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct LegacyInvitation {
        schema_version: String,
        request_id: String,
        collaboration_id: String,
        op: String,
        member: Value,
        scope_ref: String,
        name: String,
        goal: String,
        members: Vec<Value>,
    }
    let test = CollaborationTrio::invite(true).await;
    let outgoing = test
        .trio
        .a
        .runtime
        .collaborations
        .lock()
        .outgoing(test.trio.a.host_ref().as_str());
    let invite = outgoing
        .into_iter()
        .find(|event| event.kind == COLLAB_MEMBER_KIND)
        .unwrap();
    assert!(
        serde_json::from_value::<LegacyInvitation>(invite.payload.clone())
            .unwrap_err()
            .to_string()
            .contains("unknown field")
    );
    let mut payload = invite.payload;
    payload.as_object_mut().unwrap().remove("mesh");
    let old: LegacyInvitation = serde_json::from_value(payload).unwrap();
    assert_eq!(old.collaboration_id, test.id);
    assert_eq!(old.schema_version, "pastey-collaboration-wire-v1");
    assert_eq!(old.op, "invite");
    assert!(uuid::Uuid::parse_str(&old.request_id).is_ok());
    assert!(old.member.is_object() && old.scope_ref.starts_with("scope:"));
    assert_eq!(old.name, "One collaboration");
    assert_eq!(old.goal, "Review the same design");
    assert_eq!(old.members.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invitation_can_only_be_declined_by_its_guest_and_withdrawn_by_its_convener() {
    let test = CollaborationTrio::invite(true).await;
    let CollaborationTrio { trio, .. } = &test;
    test.until("both invites arrived", || {
        [&trio.b, &trio.c]
            .iter()
            .all(|host| host.runtime.collaborations.lock().invitations().len() == 1)
    })
    .await;
    let decline = json!({
        "schemaVersion": "pastey-collaboration-wire-v1",
        "requestId": uuid::Uuid::new_v4().to_string(),
        "collaborationId": test.id,
        "op": "decline",
        "member": {"alias": "beta", "provider": "codex"},
    });
    crate::commands::present_device_identity_over(
        trio.c.runtime.clone(),
        trio.c
            .runtime
            .resolve_current_remote_host_session(ROOM, &trio.a.host_ref())
            .await
            .unwrap()
            .binding(),
    )
    .await
    .unwrap();
    assert!(trio
        .send_native(&trio.c, &trio.a, COLLAB_MEMBER_KIND, decline)
        .await
        .is_err());
    assert_eq!(test.view(&trio.a).summary.members.len(), 3);
    trio.a
        .runtime
        .collaborations
        .lock()
        .remove_member(&test.id, "beta")
        .unwrap();
    test.until("B's invitation was withdrawn", || {
        trio.b
            .runtime
            .collaborations
            .lock()
            .invitations()
            .is_empty()
    })
    .await;
    assert!(remote::answer(&trio.b.runtime, &test.id, "beta", true).is_err());
    assert_eq!(trio.c.runtime.collaborations.lock().invitations().len(), 1);
    remote::answer(&trio.c.runtime, &test.id, "gamma", true).unwrap();
    test.until("C accepted independently", || {
        test.view(&trio.a)
            .summary
            .members
            .iter()
            .any(|member| member.member.alias == "gamma" && member.member.invite.is_none())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn larger_entries_cross_and_oversize_entries_settle_for_each_peer() {
    let test = CollaborationTrio::invite(true).await;
    test.accept().await;
    let CollaborationTrio { trio, .. } = &test;
    let files = |count| -> EntryBodyV1 {
        let added: Vec<_> = (0..count)
            .map(|index| format!("{index}/{}", "a".repeat(900)))
            .collect();
        serde_json::from_value(json!({
            "type": "files_outside", "alias": "gamma", "added": added, "changed": [], "removed": [], "total": count,
        })).unwrap()
    };
    let body = |count| {
        trio.c
            .runtime
            .collaborations
            .lock()
            .append_for_test(
                &test.id,
                Some("gamma"),
                crate::collaboration::BasisV1::Fact,
                files(count),
            )
            .unwrap()
    };
    let kept = body(12);
    let too_large = body(20);
    test.until("both entries settled for both peers", || {
        [(&kept, false), (&too_large, true)]
            .iter()
            .all(|(id, refused)| {
                test.entry(&trio.c, id).is_some_and(|entry| {
                    entry.outbox.len() == 2
                        && entry.outbox.values().all(|state| {
                            if *refused {
                                matches!(state, OutboxV1::Refused { .. })
                            } else {
                                matches!(state, OutboxV1::Delivered { .. })
                            }
                        })
                })
            })
    })
    .await;
    for host in [&trio.a, &trio.b] {
        assert!(test.entry(host, &kept).is_some());
        assert!(test.entry(host, &too_large).is_none());
    }
    assert!(test.view(&trio.c).entries.iter().any(|entry|
        matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("exceeded the Journal"))));
}
