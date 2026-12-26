//! Stage L3/L4 acceptance: three real Hosts on one Bridge over the
//! production room router (`RuntimeTrioV1`). Every pair is pinned to each
//! other within the one Bridge, as adding a device leaves it. Each test
//! checks that one peer cannot cancel, inherit, revoke or purge another
//! peer's work, and that what a peer's departure, lost session or fresh
//! trust ends is only that peer's. Adding a device stays switched off in the
//! product; these tests build the Bridge directly.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use super::runtime_pair_tests::{introduce, start_host, PairHostV1, ONE_PAIR_AT_A_TIME, ROOM};
use crate::native_agent::{NativeAgentTaskStateV1, NATIVE_AGENT_PROTOCOL_SCHEMA};
use crate::storage::{self, PinModeV1};

pub(crate) fn device_key(host: &PairHostV1) -> [u8; 32] {
    let master_key = crate::config::master_key(&host.runtime.config.read()).unwrap();
    crate::device_identity::load_or_create(&host.runtime.paths, &master_key)
        .unwrap()
        .public_key()
}

/// Three Hosts, one Bridge: `a` is the Host under test; `b` and `c` are
/// its two other devices.
pub(crate) struct RuntimeTrioV1 {
    _turn: tokio::sync::MutexGuard<'static, ()>,
    pub(crate) root: PathBuf,
    pub(crate) a: PairHostV1,
    pub(crate) b: PairHostV1,
    pub(crate) c: PairHostV1,
}

impl Drop for RuntimeTrioV1 {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl RuntimeTrioV1 {
    pub(crate) async fn new() -> Self {
        let turn = ONE_PAIR_AT_A_TIME.lock().await;
        let root = std::env::temp_dir().join(format!("pastey-rc-trio-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let a = start_host(&root, "a").await;
        let b = start_host(&root, "b").await;
        let c = start_host(&root, "c").await;
        for (local, peer) in [(&a, &b), (&a, &c), (&b, &a), (&b, &c), (&c, &a), (&c, &b)] {
            introduce(local, peer);
            storage::pin_bridge_peer_as(
                &local.runtime.paths,
                ROOM,
                peer.host_ref().as_str(),
                &device_key(peer),
                PinModeV1::Add,
            )
            .unwrap();
        }
        Self {
            _turn: turn,
            root,
            a,
            b,
            c,
        }
    }

    /// `from` sends one Room Control event to `to` over their own session.
    async fn send(
        &self,
        from: &PairHostV1,
        to: &PairHostV1,
        build: impl Fn(&crate::room_control::RoomControlSessionContext) -> Value,
    ) -> crate::error::AppResult<()> {
        let session = from
            .runtime
            .resolve_current_remote_host_session(ROOM, &to.host_ref())
            .await?;
        let route = &session.binding().peer_route_ref;
        let context =
            crate::room_control::room_control_session_context_for_peer(&from.runtime, ROOM, route)?;
        crate::room_control::send_room_control_event_with_backpressure(
            from.runtime.clone(),
            ROOM,
            || Ok(build(&context)),
            Some(crate::room_control::selected_peer_route(ROOM, route)),
            Duration::from_secs(4),
        )
        .await
        .map(|_| ())
    }

    pub(crate) async fn send_native(
        &self,
        from: &PairHostV1,
        to: &PairHostV1,
        kind: &str,
        payload: Value,
    ) -> crate::error::AppResult<()> {
        self.send(from, to, |context| {
            crate::room_control::native_agent_event(kind, payload.clone(), context).unwrap()
        })
        .await
    }

    /// `a` holds a queued task `peer` asked it for.
    pub(crate) fn hold(&self, peer: &PairHostV1, task_id: &str) {
        self.a
            .runtime
            .native_agents
            .lock()
            .hold_peer_task_for_test(ROOM, peer.host_ref().as_str(), task_id)
            .unwrap();
    }

    pub(crate) fn state(&self, task_id: &str) -> Option<NativeAgentTaskStateV1> {
        self.a
            .runtime
            .native_agents
            .lock()
            .task_state_for_test(task_id)
    }

    fn pinned(&self, peer: &PairHostV1) -> bool {
        storage::bridge_peer_pin(&self.a.runtime.paths, ROOM, Some(peer.host_ref().as_str()))
            .unwrap()
            .is_some()
    }

    pub(crate) fn give_full_access(&self, peer: &PairHostV1) {
        crate::full_access::grant_full_access(
            &self.a.runtime.paths,
            &self.a.host_ref(),
            &crate::full_access::GrantFullAccessV1 {
                room_id: ROOM.into(),
                peer_host_ref: Some(peer.host_ref().as_str().into()),
                expected_fingerprint: None,
                understood: true,
            },
            peer.name,
            storage::now_ts(),
        )
        .unwrap();
    }

    pub(crate) fn holds_full_access(&self, peer: &PairHostV1) -> bool {
        storage::active_full_access_grants(&self.a.runtime.paths)
            .unwrap()
            .iter()
            .any(|grant| grant.bridge_id == ROOM && grant.peer_host_ref == peer.host_ref().as_str())
    }
}

pub(crate) fn cancel(a: &PairHostV1, task_id: &str) -> Value {
    json!({
        "schemaVersion": NATIVE_AGENT_PROTOCOL_SCHEMA,
        "taskId": task_id,
        "targetHostRef": a.host_ref().as_str(),
    })
}

/// A task B asked A for is cancelled only by B: C's cancellation is refused
/// before anything happens to it, over C's own authenticated session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_peer_cannot_cancel_another_peers_task() {
    let trio = RuntimeTrioV1::new().await;
    let task = "native-agent:held-by-b";
    trio.hold(&trio.b, task);

    assert!(trio
        .send_native(
            &trio.c,
            &trio.a,
            "native_agent.cancel",
            cancel(&trio.a, task)
        )
        .await
        .is_err());
    assert_eq!(trio.state(task), Some(NativeAgentTaskStateV1::Queued));

    trio.send_native(
        &trio.b,
        &trio.a,
        "native_agent.cancel",
        cancel(&trio.a, task),
    )
    .await
    .unwrap();
    assert_eq!(trio.state(task), Some(NativeAgentTaskStateV1::Cancelled));
}

/// A task A asked B for takes its status only from B: C cannot report it
/// done, even naming B as the executing Host.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_peer_cannot_report_on_a_task_another_peer_runs() {
    let trio = RuntimeTrioV1::new().await;
    let task = "native-agent:asked-of-b";
    let queued = trio
        .a
        .runtime
        .native_agents
        .lock()
        .queue_bridge_remote_task(
            ROOM,
            task,
            trio.b.host_ref().as_str(),
            r"C:\Users\someone\project",
            "answer me",
        )
        .unwrap();
    let mut done = queued.clone();
    done.state = NativeAgentTaskStateV1::Running;
    let status = json!({
        "schemaVersion": NATIVE_AGENT_PROTOCOL_SCHEMA,
        "taskId": task,
        "executingHostRef": trio.b.host_ref().as_str(),
        "status": done,
    });

    assert!(trio
        .send_native(&trio.c, &trio.a, "native_agent.status", status.clone())
        .await
        .is_err());
    assert_eq!(trio.state(task), Some(queued.state.clone()));

    trio.send_native(&trio.b, &trio.a, "native_agent.status", status)
        .await
        .unwrap();
    assert_eq!(trio.state(task), Some(NativeAgentTaskStateV1::Running));
}

/// C leaves the Bridge: A ends only what C held. B stays pinned and
/// connected, keeps its task and its Full Access, and still reaches A.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_departing_peer_takes_only_its_own_work() {
    let trio = RuntimeTrioV1::new().await;
    trio.hold(&trio.b, "native-agent:held-by-b");
    trio.hold(&trio.c, "native-agent:held-by-c");
    trio.give_full_access(&trio.b);
    trio.give_full_access(&trio.c);

    trio.send(&trio.c, &trio.a, |context| {
        crate::room_control::bridge_departure_event(
            crate::room_control::BridgeDepartureKind::Burn,
            context,
        )
        .unwrap()
    })
    .await
    .unwrap();

    assert!(!trio.pinned(&trio.c));
    assert!(trio.pinned(&trio.b));
    assert_eq!(trio.state("native-agent:held-by-c"), None);
    assert_eq!(
        trio.state("native-agent:held-by-b"),
        Some(NativeAgentTaskStateV1::Queued)
    );
    assert!(!trio.holds_full_access(&trio.c));
    assert!(trio.holds_full_access(&trio.b));
    // B's session is untouched: its requests still reach A and act.
    trio.send_native(
        &trio.b,
        &trio.a,
        "native_agent.cancel",
        cancel(&trio.a, "native-agent:held-by-b"),
    )
    .await
    .unwrap();
    assert_eq!(
        trio.state("native-agent:held-by-b"),
        Some(NativeAgentTaskStateV1::Cancelled)
    );
}

/// C's session ends (its liveness failed): only C's unobserved task needs
/// reconciliation; B's task, Reviews and session are untouched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_session_ends_only_that_peers_session() {
    let trio = RuntimeTrioV1::new().await;
    trio.hold(&trio.b, "native-agent:held-by-b");
    trio.hold(&trio.c, "native-agent:held-by-c");

    trio.a
        .runtime
        .purge_room_peer(ROOM, trio.c.host_ref().as_str());

    assert_eq!(
        trio.state("native-agent:held-by-c"),
        Some(NativeAgentTaskStateV1::Interrupted)
    );
    assert_eq!(
        trio.state("native-agent:held-by-b"),
        Some(NativeAgentTaskStateV1::Queued)
    );
    trio.send_native(
        &trio.b,
        &trio.a,
        "native_agent.cancel",
        cancel(&trio.a, "native-agent:held-by-b"),
    )
    .await
    .unwrap();
}

/// C pairs anew with another key (adding a device): fresh trust for C
/// alone. B keeps its task and Full Access; C starts with nothing and may
/// act again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fresh_trust_of_one_peer_purges_only_that_peer() {
    let trio = RuntimeTrioV1::new().await;
    trio.hold(&trio.b, "native-agent:held-by-b");
    trio.hold(&trio.c, "native-agent:held-by-c");
    trio.give_full_access(&trio.b);
    trio.give_full_access(&trio.c);

    crate::commands::establish_fresh_peer_trust(
        &trio.a.runtime,
        ROOM,
        trio.c.host_ref().as_str(),
        &[9u8; 32],
        PinModeV1::Add,
    )
    .unwrap();

    assert_eq!(trio.state("native-agent:held-by-c"), None);
    assert!(!trio.holds_full_access(&trio.c));
    assert_eq!(
        trio.state("native-agent:held-by-b"),
        Some(NativeAgentTaskStateV1::Queued)
    );
    assert!(trio.holds_full_access(&trio.b));
    // Readmitted: C may own a new task again.
    trio.hold(&trio.c, "native-agent:new-of-c");
}

/// A knows both peers. B and C only gain a route when they pair directly.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shared_bridge_does_not_introduce_its_peers_to_each_other() {
    let trio = RuntimeTrioV1::new().await;
    for (local, peer) in [(&trio.b, &trio.c), (&trio.c, &trio.b)] {
        storage::remove_departed_bridge_peer(&local.runtime.paths, ROOM, &peer.route_ref())
            .unwrap();
        assert!(local
            .runtime
            .resolve_current_remote_host_session(ROOM, &peer.host_ref())
            .await
            .is_err());
    }
    trio.hold(&trio.b, "native-agent:with-a-direct-route");
    trio.send_native(
        &trio.b,
        &trio.a,
        "native_agent.cancel",
        cancel(&trio.a, "native-agent:with-a-direct-route"),
    )
    .await
    .unwrap();
    assert_eq!(
        trio.state("native-agent:with-a-direct-route"),
        Some(NativeAgentTaskStateV1::Cancelled)
    );
}

/// A Full Access grant to B admits B only: it is found for B's proven
/// device and session, never for C's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_peers_full_access_admits_no_other_peer() {
    let trio = RuntimeTrioV1::new().await;
    trio.give_full_access(&trio.b);
    for peer in [&trio.b, &trio.c] {
        let session = peer
            .runtime
            .resolve_current_remote_host_session(ROOM, &trio.a.host_ref())
            .await
            .unwrap();
        crate::commands::present_device_identity_over(peer.runtime.clone(), session.binding())
            .await
            .unwrap();
    }
    let now = storage::now_ts();
    let admitted = |peer: &PairHostV1| {
        let binding = crate::host_runtime::current_host_session_binding(
            &trio.a.runtime,
            ROOM,
            &peer.route_ref(),
        )
        .unwrap();
        let device = crate::host_runtime::verified_peer_device_for(&trio.a.runtime, &binding)
            .expect("proven device");
        crate::full_access::admitting_grant(&trio.a.runtime.paths, &device, &binding, now).unwrap()
    };
    assert!(admitted(&trio.b).is_some());
    assert!(admitted(&trio.c).is_none());
}

/// Burn tells every connected peer, each over its own session; the managed
/// Bridge Plan path is refused on a Bridge paired with several devices.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn burn_tells_every_peer_and_bridge_plans_need_a_single_peer() {
    let trio = RuntimeTrioV1::new().await;
    let refused = crate::room_control::send_room_control_event(
        trio.a.runtime.clone(),
        ROOM,
        json!({ "kind": "bridge_plan.v2.review_request" }),
        Some(crate::room_control::selected_peer_route(
            ROOM,
            &trio.b.route_ref(),
        )),
    )
    .await
    .unwrap_err();
    assert!(
        refused.message().contains("paired with one device"),
        "{}",
        refused.message()
    );

    assert!(
        crate::commands::burn_room_and_notify(trio.a.runtime.clone(), ROOM)
            .await
            .unwrap()
    );
    assert!(storage::is_burned_bridge(&trio.a.runtime.paths, ROOM).unwrap());
    for (remaining, other) in [(&trio.b, &trio.c), (&trio.c, &trio.b)] {
        let pins = storage::bridge_peer_pins(&remaining.runtime.paths, ROOM).unwrap();
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].peer_host_ref, other.host_ref().as_str());
        remaining
            .runtime
            .resolve_current_remote_host_session(ROOM, &other.host_ref())
            .await
            .unwrap();
    }
}

/// A's user forgets C: A ends C's sessions, pin and work only. B stays
/// pinned, connected and in possession of its task and Full Access.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn forgetting_one_device_leaves_the_other_peers_alone() {
    let trio = RuntimeTrioV1::new().await;
    trio.hold(&trio.b, "native-agent:held-by-b");
    trio.hold(&trio.c, "native-agent:held-by-c");
    trio.give_full_access(&trio.b);
    trio.give_full_access(&trio.c);
    let key = device_key(&trio.c);
    storage::remember_known_device(&trio.a.runtime.paths, &key, trio.c.host_ref().as_str(), "c")
        .unwrap();

    crate::commands::forget_known_device_now(
        &trio.a.runtime,
        &crate::device_identity::fingerprint(&key),
    )
    .unwrap();

    assert!(!trio.pinned(&trio.c));
    assert!(trio.pinned(&trio.b));
    assert_eq!(trio.state("native-agent:held-by-c"), None);
    assert_eq!(
        trio.state("native-agent:held-by-b"),
        Some(NativeAgentTaskStateV1::Queued)
    );
    assert!(!trio.holds_full_access(&trio.c));
    assert!(trio.holds_full_access(&trio.b));
    let connected: Vec<_> = storage::list_bridge_peer_endpoints(&trio.a.runtime.paths, ROOM)
        .unwrap()
        .into_iter()
        .filter(|peer| peer.liveness == crate::models::BridgePeerLiveness::Connected)
        .filter_map(|peer| peer.logical_host_ref)
        .collect();
    assert_eq!(connected, vec![trio.b.host_ref().as_str().to_owned()]);
    trio.send_native(
        &trio.b,
        &trio.a,
        "native_agent.cancel",
        cancel(&trio.a, "native-agent:held-by-b"),
    )
    .await
    .unwrap();
}

/// Full Access is per paired device: the Bridge view lists each device
/// with its own grant, and revoking B's leaves C's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn full_access_is_given_and_revoked_per_device() {
    let trio = RuntimeTrioV1::new().await;
    trio.give_full_access(&trio.b);
    trio.give_full_access(&trio.c);
    let view = crate::full_access::bridge_full_access(&trio.a.runtime.paths, ROOM).unwrap();
    assert_eq!(view.devices.len(), 2);
    assert!(view.devices.iter().all(|device| device.grant.is_some()));

    crate::full_access::revoke_full_access_of(
        &trio.a.runtime.paths,
        ROOM,
        Some(trio.b.host_ref().as_str()),
    )
    .unwrap();
    assert!(!trio.holds_full_access(&trio.b));
    assert!(trio.holds_full_access(&trio.c));
    let info = storage::room_to_info_with_bridge_peers(
        &trio.a.runtime.paths,
        storage::get_room_by_id(&trio.a.runtime.paths, ROOM).unwrap(),
        &crate::config::master_key(&trio.a.runtime.config.read()).unwrap(),
    )
    .unwrap();
    assert_eq!(info.paired_devices.len(), 2);
    assert!(info.paired_devices.iter().all(|device| device.connected));
}
