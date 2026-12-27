//! Two real Hosts over loopback HTTP: each runs the production room router
//! (`transfer::room_router`), so every event crosses the real encrypted
//! Room Control delivery, the real receive handler and its replay, rate and
//! capacity rules. Only the rate limiter's clock is moved by tests
//! (`limiter_skew_seconds`), so hundreds of exchanges fit in a test run;
//! event lifetimes and every authority check keep real time.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    config::StoredConfig,
    error::AppResult,
    host_identity::HostRef,
    host_runtime::{
        ActiveRoomServer, HostEvent, HostEventSink, HostRuntime, RuntimeTask, RuntimeTaskSpawner,
    },
    models::{BridgePeerJoinMethod, BridgePeerLiveness, LocalRole, StoredBridgePeerEndpoint},
    storage::{self, AppPaths},
};

pub(crate) const ROOM: &str = "room-control-pair";

/// Keeps only Transfer progress events, with when each was emitted, for
/// tests that check what a user would see during a transfer.
#[derive(Default)]
pub(crate) struct PairEvents {
    transfer: parking_lot::Mutex<Vec<(std::time::Instant, serde_json::Value)>>,
    clipboard: parking_lot::Mutex<Vec<String>>,
}

impl PairEvents {
    pub(crate) fn transfer_events(&self) -> Vec<(std::time::Instant, serde_json::Value)> {
        self.transfer.lock().clone()
    }
}

impl HostEventSink for PairEvents {
    fn emit(&self, event: HostEvent) -> AppResult<()> {
        if event.name == "pastey://transfer-progress" {
            self.transfer
                .lock()
                .push((std::time::Instant::now(), event.payload));
        }
        Ok(())
    }

    fn write_clipboard(&self, text: &str) -> AppResult<()> {
        self.clipboard.lock().push(text.to_owned());
        Ok(())
    }

    fn write_clipboard_image(&self, rgba: Vec<u8>, width: u32, height: u32) -> AppResult<()> {
        assert_eq!(rgba.len(), (width * height * 4) as usize);
        self.clipboard
            .lock()
            .push(format!("image {width}x{height}"));
        Ok(())
    }

    fn clipboard_for_test(&self) -> Vec<String> {
        self.clipboard.lock().clone()
    }
}

/// Spawn background work on the pair's runtime, including from other threads.
struct TokioSpawner(tokio::runtime::Handle);

impl RuntimeTaskSpawner for TokioSpawner {
    fn spawn(&self, task: RuntimeTask) {
        self.0.spawn(task);
    }
}

pub(crate) struct PairHostV1 {
    pub(crate) runtime: Arc<HostRuntime>,
    pub(crate) events: Arc<PairEvents>,
    pub(crate) name: &'static str,
    pub(crate) port: u16,
    secret: [u8; 32],
}

impl PairHostV1 {
    pub(crate) fn host_ref(&self) -> HostRef {
        self.runtime.local_host_ref.clone()
    }

    fn public_key(&self) -> String {
        crate::crypto::encode_key(&crate::crypto::transport_public_key(&self.secret))
    }

    pub(crate) fn route_ref(&self) -> String {
        format!("route-{}", self.name)
    }
}

/// One pair at a time: each test drives two Hosts as fast as it can, and
/// several at once would only measure this machine's CPU (the liveness
/// probe every request makes has a 1.8 s bound).
pub(crate) static ONE_PAIR_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) struct RuntimePairV1 {
    _turn: tokio::sync::MutexGuard<'static, ()>,
    pub(crate) root: PathBuf,
    pub(crate) mac: PairHostV1,
    pub(crate) windows: PairHostV1,
}

fn config(device_id: &str) -> StoredConfig {
    StoredConfig {
        version: 5,
        default_expiry_minutes: 15,
        inbox_dir: None,
        auto_burn_after_download: false,
        save_received_files_to_inbox: true,
        save_received_images_to_inbox: true,
        transfer_window_override: None,
        internet_congestion_control: None,
        dev_tools_enabled: false,
        micro_flow_group_mode: "off".into(),
        shortcut: "test".into(),
        app_secret: crate::crypto::encode_key(&[23u8; 32]),
        device_id: device_id.into(),
        internet: Default::default(),
    }
}

pub(crate) async fn start_host(root: &Path, name: &'static str) -> PairHostV1 {
    let paths = AppPaths::new(root.join(name), root.join(format!("{name}-logs")));
    paths.ensure_directories().unwrap();
    storage::init_database(&paths).unwrap();
    // Wrapped by this Host's own master key, as the app does, so payloads
    // of the Bridge (a received file) can be stored and read.
    storage::create_room(
        &paths,
        &crate::config::master_key(&config(name)).unwrap(),
        "12345678",
        60,
        LocalRole::Creator,
        Some(ROOM.into()),
        None,
    )
    .unwrap();
    storage::set_room_status(&paths, ROOM, crate::models::RoomStatus::Active).unwrap();
    let events = Arc::new(PairEvents::default());
    let runtime = Arc::new(
        HostRuntime::new(
            paths,
            config(name),
            events.clone(),
            Arc::new(TokioSpawner(tokio::runtime::Handle::current())),
        )
        .unwrap(),
    );
    let mut host = PairHostV1 {
        runtime,
        events,
        name,
        port: 0,
        secret: [0; 32],
    };
    serve(&mut host).await;
    host
}

/// A Host with no Bridge yet, as a device about to pair with one.
pub(crate) fn bare_host(root: &Path, name: &'static str) -> Arc<HostRuntime> {
    let paths = AppPaths::new(root.join(name), root.join(format!("{name}-logs")));
    paths.ensure_directories().unwrap();
    storage::init_database(&paths).unwrap();
    Arc::new(
        HostRuntime::new(
            paths,
            config(name),
            Arc::new(PairEvents::default()),
            Arc::new(TokioSpawner(tokio::runtime::Handle::current())),
        )
        .unwrap(),
    )
}

/// (Re)starts this Host's room server: a new port and transport key, as
/// after a restart of Pastey or a Room Repair.
pub(crate) async fn serve(host: &mut PairHostV1) {
    if let Some(mut previous) = host.runtime.active_servers.lock().remove(ROOM) {
        if let Some(shutdown) = previous.shutdown.take() {
            let _ = shutdown.send(());
        }
    }
    let secret = crate::crypto::generate_transport_secret();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = crate::transfer::room_router(host.runtime.clone(), ROOM);
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
        })
        .await;
    });
    host.runtime.active_servers.lock().insert(
        ROOM.into(),
        ActiveRoomServer {
            room_id: ROOM.into(),
            port,
            expires_at: storage::now_ts() + 3_600,
            transport_secret: secret,
            shutdown: Some(shutdown_tx),
        },
    );
    host.port = port;
    host.secret = secret;
}

/// `local` records `peer` as its connected Bridge peer.
pub(crate) fn introduce(local: &PairHostV1, peer: &PairHostV1) {
    introduce_at(local, peer, peer.port);
}

/// `local` records `peer` as its connected Bridge peer, reached at `port`
/// on loopback: its room server, or a tunnel toward it.
pub(crate) fn introduce_at(local: &PairHostV1, peer: &PairHostV1, port: u16) {
    storage::upsert_bridge_peer_endpoint(
        &local.runtime.paths,
        &StoredBridgePeerEndpoint {
            room_id: ROOM.into(),
            peer_session_id: peer.route_ref(),
            display_name: Some(peer.name.into()),
            endpoint_host: Some("127.0.0.1".into()),
            endpoint_port: Some(port),
            transport_public_key: Some(peer.public_key()),
            liveness: BridgePeerLiveness::Connected,
            join_method: BridgePeerJoinMethod::ManualCode,
            logical_host_ref: Some(peer.host_ref().as_str().into()),
            durable_identity_id: None,
            updated_at: storage::now_ts(),
        },
    )
    .unwrap();
}

impl RuntimePairV1 {
    pub(crate) async fn new() -> Self {
        let turn = ONE_PAIR_AT_A_TIME.lock().await;
        let root = std::env::temp_dir().join(format!("pastey-rc-pair-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let mac = start_host(&root, "mac").await;
        let windows = start_host(&root, "windows").await;
        introduce(&mac, &windows);
        introduce(&windows, &mac);
        Self {
            _turn: turn,
            root,
            mac,
            windows,
        }
    }

    /// Moves both rate limiters' clocks forward.
    pub(crate) fn advance(&self, seconds: i64) {
        for host in [&self.mac, &self.windows] {
            host.runtime.room_control.lock().limiter_skew_seconds += seconds;
        }
    }

    /// Windows restarts its room server (Pastey restart or Room Repair):
    /// new port and transport key, which the Mac learns as on reconnect.
    pub(crate) async fn restart_windows_server(&mut self) {
        crate::room_control::clear_room_control_state(&self.windows.runtime, ROOM);
        serve(&mut self.windows).await;
        introduce(&self.mac, &self.windows);
    }

    /// The real "Check Codex" path: resolve the exact current remote Host
    /// session, then ask it for its capabilities and wait for the answer.
    pub(crate) async fn mac_checks_windows_capabilities(
        &self,
    ) -> AppResult<crate::peer_capabilities::PeerCapabilityProjection> {
        let session = self
            .mac
            .runtime
            .resolve_current_remote_host_session(ROOM, &self.windows.host_ref())
            .await?;
        session
            .request_capability_projection(self.mac.runtime.clone())
            .await
    }

    pub(crate) async fn windows_checks_mac_capabilities(
        &self,
    ) -> AppResult<crate::peer_capabilities::PeerCapabilityProjection> {
        let session = self
            .windows
            .runtime
            .resolve_current_remote_host_session(ROOM, &self.mac.host_ref())
            .await?;
        session
            .request_capability_projection(self.windows.runtime.clone())
            .await
    }
}

pub(crate) const THREAD: &str = "019a0000-0000-7000-8000-000000000001";
pub(crate) const MARKER: &str = "turn-0042";

/// A fake Codex on Windows with one idle thread in `PasteySessionTest`.
/// It answers the availability probes and Codex's app-server protocol as
/// Codex 0.163 does for a continuation, takes the thread's writer lock
/// while it runs, and records each `turn/start` it receives.
pub(crate) struct WindowsCodexV1 {
    pub(crate) workspace: PathBuf,
    turn_starts: PathBuf,
    pub(crate) program: PathBuf,
    root: PathBuf,
}

impl Drop for WindowsCodexV1 {
    fn drop(&mut self) {
        if let Some(parent) = self.workspace.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }
}

impl WindowsCodexV1 {
    /// From now on each turn asks Windows's user to approve `make` before
    /// it runs, and finishes once answered.
    pub(crate) fn asks_approval(&self) {
        std::fs::write(self.root.join("ask-approval"), "").unwrap();
    }

    /// Each answer Codex received to an approval request.
    pub(crate) fn approval_answers(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("approval-answers"))
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    pub(crate) fn turn_starts(&self) -> usize {
        std::fs::read_to_string(&self.turn_starts)
            .map(|text| text.lines().count())
            .unwrap_or(0)
    }

    /// Each `turn/start` request line Windows's Codex received.
    pub(crate) fn turn_start_lines(&self) -> Vec<String> {
        std::fs::read_to_string(&self.turn_starts)
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }
}

#[cfg(unix)]
pub(crate) fn install_windows_codex(pair: &RuntimePairV1) -> WindowsCodexV1 {
    use std::os::unix::fs::PermissionsExt;
    // Under the crate, as other share tests do: a temporary folder may be
    // refused as too broad to share.
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/pastey-test-rc-pair")
        .join(uuid::Uuid::new_v4().to_string())
        .join("PasteySessionTest");
    std::fs::create_dir_all(&workspace).unwrap();
    let workspace = workspace.canonicalize().unwrap();
    let home = pair.root.join("codex-home");
    std::fs::create_dir_all(home.join("thread-writer-locks")).unwrap();
    let lock = home
        .join("thread-writer-locks")
        .join(format!("{THREAD}.lock"));
    let turn_starts = pair.root.join("turn-starts");
    let script = format!(
        r#"#!/bin/sh
if [ "$1" = "--version" ]; then echo "codex-cli 0.163.0"; exit 0; fi
if [ "$2" = "--help" ]; then exit 0; fi
while IFS= read -r line; do
  case "$line" in
    *'"id":1,'*) echo '{{"id":1,"result":{{"userAgent":"Pastey/0.163.0 (fixture)"}}}}' ;;
    *'"id":2,'*) echo '{{"id":2,"result":{{"thread":{{"id":"{THREAD}"}}}}}}' ;;
    *'"id":6,'*) touch '{lock}'; echo '{{"id":6,"result":{{"thread":{{"id":"{THREAD}"}}}}}}' ;;
    *'"id":7,'*) echo '{{"id":7,"result":{{"data":[{{"id":"{MARKER}","status":"completed"}}]}}}}' ;;
    *'"id":8,'*) echo '{{"id":8,"result":{{"thread":{{"id":"{THREAD}","cwd":"{cwd}"}}}}}}' ;;
    *'"id":9,'*) echo '{{"id":9,"result":{{"data":[{{"id":"{THREAD}","cwd":"{cwd}"}}],"nextCursor":null}}}}' ;;
    *'"method":"model/list"'*) id=$(printf '%s' "$line" | sed -n 's/^{{"id":\([0-9]*\).*/\1/p')
      echo "{{\"id\":$id,\"result\":{{\"data\":[{{\"id\":\"gpt-6-luna\",\"displayName\":\"GPT-6-Luna\",\"description\":\"Fast\",\"hidden\":false,\"isDefault\":false,\"defaultReasoningEffort\":\"low\",\"supportedReasoningEfforts\":[{{\"reasoningEffort\":\"low\",\"description\":\"Fast\"}}]}}],\"nextCursor\":null}}}}" ;;
    *'"method":"thread/list"'*) id=$(printf '%s' "$line" | sed -n 's/^{{"id":\([0-9]*\).*/\1/p')
      echo "{{\"id\":$id,\"result\":{{\"data\":[{{\"id\":\"{THREAD}\",\"cwd\":\"{cwd}\"}}],\"nextCursor\":null}}}}" ;;
    *'"method":"thread/turns/list"'*|*'"method":"thread/items/list"'*) id=$(printf '%s' "$line" | sed -n 's/^{{"id":\([0-9]*\).*/\1/p')
      echo "{{\"id\":$id,\"result\":{{\"data\":[],\"nextCursor\":null}}}}" ;;
    *'"method":"config/read"'*) id=$(printf '%s' "$line" | sed -n 's/^{{"id":\([0-9]*\).*/\1/p')
      echo "{{\"id\":$id,\"result\":{{\"config\":{{}}}}}}" ;;
    *'"id":"approval-1"'*) printf '%s\n' "$line" >> '{answers}'
      echo '{{"method":"item/completed","params":{{"threadId":"{THREAD}","turnId":"turn-new","item":{{"type":"agentMessage","id":"m1","text":"done","phase":"final_answer"}}}}}}'
      echo '{{"method":"turn/completed","params":{{"threadId":"{THREAD}","turn":{{"id":"turn-new","items":[],"status":"completed","error":null}}}}}}' ;;
    *'"id":3,'*) printf '%s\n' "$line" >> '{starts}'
      echo '{{"id":3,"result":{{"turn":{{"id":"turn-new"}}}}}}'
      if [ -f '{ask}' ]; then
      echo '{{"id":"approval-1","method":"item/commandExecution/requestApproval","params":{{"threadId":"{THREAD}","turnId":"turn-new","itemId":"cmd-1","startedAtMs":1,"command":"make","cwd":"{cwd}"}}}}'
      elif [ ! -f '{hold}' ]; then
      echo '{{"method":"item/completed","params":{{"threadId":"{THREAD}","turnId":"turn-new","item":{{"type":"agentMessage","id":"m1","text":"continued","phase":"final_answer"}}}}}}'
      echo '{{"method":"turn/completed","params":{{"threadId":"{THREAD}","turn":{{"id":"turn-new","items":[],"status":"completed","error":null}}}}}}'
      fi ;;
    *'turn/interrupt'*) echo interrupt >> '{interrupts}'
      echo '{{"method":"turn/completed","params":{{"threadId":"{THREAD}","turn":{{"id":"turn-new","items":[],"status":"interrupted","error":null}}}}}}' ;;
  esac
done
rm -f '{lock}'
"#,
        lock = lock.display(),
        cwd = workspace.display(),
        starts = turn_starts.display(),
        hold = pair.root.join("hold-turns").display(),
        ask = pair.root.join("ask-approval").display(),
        answers = pair.root.join("approval-answers").display(),
        interrupts = pair.root.join("interrupts").display(),
    );
    let program = pair.root.join("codex-fixture");
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    pair.windows
        .runtime
        .native_agents
        .lock()
        .add_codex_thread_adapter_for_test(&program, &home);
    WindowsCodexV1 {
        workspace,
        turn_starts,
        program,
        root: pair.root.clone(),
    }
}

impl RuntimePairV1 {
    async fn mac_session(&self) -> AppResult<crate::bridge_lifecycle::CurrentRemoteHostSession> {
        self.mac
            .runtime
            .resolve_current_remote_host_session(ROOM, &self.windows.host_ref())
            .await
    }

    /// The Mac shows its identity to Windows over the current session, as
    /// the Bridge view and every session query do.
    pub(crate) async fn mac_presents_identity(&self) -> AppResult<()> {
        let session = self.mac_session().await?;
        crate::commands::present_device_identity_over(self.mac.runtime.clone(), session.binding())
            .await
    }

    fn windows_sees_mac(&self) -> Vec<crate::device_identity::VerifiedPeerDevice> {
        crate::host_runtime::current_verified_peer_devices(&self.windows.runtime)
    }

    /// On Windows, inside this Bridge: trust the Mac (once) and share
    /// `PasteySessionTest` with it.
    pub(crate) async fn windows_shares(
        &self,
        codex: &WindowsCodexV1,
        read_sessions: bool,
        agent_requests: bool,
    ) -> crate::session_read_access::SessionReadGrantViewV1 {
        self.share_folder(&codex.workspace, read_sessions, agent_requests)
            .await
    }

    async fn share_folder(
        &self,
        folder: &std::path::Path,
        read_sessions: bool,
        agent_requests: bool,
    ) -> crate::session_read_access::SessionReadGrantViewV1 {
        self.mac_presents_identity().await.unwrap();
        let current = self.windows_sees_mac();
        let mac = current
            .iter()
            .find(|device| device.binding.bridge_id == ROOM)
            .unwrap();
        crate::device_trust::trust_seen_device(
            &self.windows.runtime.paths,
            &current,
            &mac.fingerprint,
            "Mac",
        )
        .unwrap();
        crate::session_read_access::share_with_bridge(
            &self.windows.runtime.paths,
            &self.windows.host_ref(),
            &current,
            &crate::session_read_access::ShareWorkspaceV1 {
                room_id: ROOM.into(),
                device_fingerprint: Some(mac.fingerprint.clone()),
                workspace_path: folder.to_string_lossy().into_owned(),
                duration_hours: 24,
                read_sessions,
                share_excerpts: false,
                agent_requests,
                agent_reads: false,
            },
            storage::now_ts(),
        )
        .unwrap()
    }

    /// The Mac asks which folders Windows shares, as the Agents tab does:
    /// identity first, then the query.
    pub(crate) async fn mac_lists_shares(
        &self,
    ) -> AppResult<crate::native_agent::sessions::remote::RemoteSessionResponseV1> {
        use crate::native_agent::sessions::remote::{
            RemoteSessionOperationV1, RemoteSessionQueryV1,
        };
        self.mac_presents_identity().await?;
        self.mac_session()
            .await?
            .request_native_sessions(
                self.mac.runtime.clone(),
                RemoteSessionQueryV1 {
                    schema_version: String::new(),
                    request_id: String::new(),
                    target_host_ref: String::new(),
                    operation: RemoteSessionOperationV1::Workspaces,
                    provider: None,
                    text: None,
                    active_within_secs: None,
                    scope_ref: None,
                    session_id: None,
                    folder: None,
                    refresh: None,
                    tool: None,
                    arguments: None,
                    task_id: None,
                },
            )
            .await
    }

    /// The Mac asks Windows which models its Codex lists, as the model
    /// picker does.
    pub(crate) async fn mac_asks_codex_models(
        &self,
    ) -> AppResult<crate::native_agent::sessions::remote::RemoteSessionResponseV1> {
        use crate::native_agent::sessions::remote::{
            RemoteSessionOperationV1, RemoteSessionQueryV1,
        };
        self.mac_presents_identity().await?;
        self.mac_session()
            .await?
            .request_native_sessions(
                self.mac.runtime.clone(),
                RemoteSessionQueryV1 {
                    schema_version: String::new(),
                    request_id: String::new(),
                    target_host_ref: String::new(),
                    operation: RemoteSessionOperationV1::Models,
                    provider: Some(crate::native_agent::sessions::PROVIDER_CODEX.into()),
                    text: None,
                    active_within_secs: None,
                    scope_ref: None,
                    session_id: None,
                    folder: None,
                    refresh: Some(true),
                    tool: None,
                    arguments: None,
                    task_id: None,
                },
            )
            .await
    }

    /// As `mac_continues`, with the model and effort its user chose.
    pub(crate) async fn mac_continues_with(
        &self,
        scope_ref: &str,
        options: &crate::native_agent::NativeSessionOptionsV1,
    ) -> Result<crate::native_agent::NativeAgentTaskStatusV1, String> {
        crate::commands::invoke_remote_native_capability(
            self.mac.runtime.clone(),
            ROOM.into(),
            self.windows.route_ref(),
            self.windows.host_ref().as_str().into(),
            crate::native_agent::CODEX_THREAD_CAPABILITY.into(),
            crate::native_agent::codex_thread_peer_input(
                scope_ref,
                THREAD,
                "Reply with the word ok",
                Some(MARKER),
                options,
            )
            .unwrap(),
        )
        .await
    }

    /// The Mac asks Windows to continue the thread, exactly as Continue
    /// session does (capability check, identity, invocation).
    pub(crate) async fn mac_continues(
        &self,
        scope_ref: &str,
    ) -> Result<crate::native_agent::NativeAgentTaskStatusV1, String> {
        crate::commands::invoke_remote_native_capability(
            self.mac.runtime.clone(),
            ROOM.into(),
            self.windows.route_ref(),
            self.windows.host_ref().as_str().into(),
            crate::native_agent::CODEX_THREAD_CAPABILITY.into(),
            crate::native_agent::codex_thread_peer_input(
                scope_ref,
                THREAD,
                "Reply with the word ok",
                Some(MARKER),
                &crate::native_agent::NativeSessionOptionsV1::default(),
            )
            .unwrap(),
        )
        .await
    }

    pub(crate) fn windows_reviews(&self) -> Vec<String> {
        self.windows
            .runtime
            .native_agents
            .lock()
            .invocation_reviews(storage::now_ts())
            .into_iter()
            .map(|review| review.task_id)
            .collect()
    }

    pub(crate) async fn windows_review_appears(&self, task_id: &str) {
        for _ in 0..200 {
            if self.windows_reviews().iter().any(|id| id == task_id) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("no Review for {task_id} on Windows");
    }

    /// Windows's user clicks Accept, through the product's Accept path.
    pub(crate) fn windows_accepts(
        &self,
        task_id: &str,
    ) -> AppResult<crate::native_agent::NativeAgentTaskStatusV1> {
        crate::commands::accept_native_invocation_review_for(&self.windows.runtime, task_id)
    }

    /// Waits until the Mac's record of `task_id` is final, from Windows's
    /// own status events.
    pub(crate) async fn mac_task_ends(
        &self,
        task_id: &str,
    ) -> crate::native_agent::NativeAgentTaskStatusV1 {
        use crate::native_agent::NativeAgentTaskStateV1::{Queued, Running};
        let mut last = None;
        for _ in 0..600 {
            let status = self
                .mac
                .runtime
                .native_agents
                .lock()
                .task_status(task_id)
                .unwrap();
            if !matches!(status.state, Queued | Running) {
                return status;
            }
            last = Some(status);
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("the Mac never learned how {task_id} ended: {last:?}");
    }

    pub(crate) fn diagnostics(&self, host: &PairHostV1) -> serde_json::Value {
        serde_json::to_value(crate::room_control::room_control_diagnostics(
            &host.runtime,
            ROOM,
        ))
        .unwrap()
    }
}

/// Accepted count of one class in a diagnostics snapshot.
pub(crate) fn accepted(diagnostics: &serde_json::Value, class: &str) -> u64 {
    class_entry(diagnostics, class)["accepted"]
        .as_u64()
        .unwrap()
}

pub(crate) fn refused(diagnostics: &serde_json::Value, class: &str, reason: &str) -> u64 {
    class_entry(diagnostics, class)["refused"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry[0] == reason)
        .map_or(0, |entry| entry[1].as_u64().unwrap())
}

fn class_entry<'a>(diagnostics: &'a serde_json::Value, class: &str) -> &'a serde_json::Value {
    diagnostics["classes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["class"] == class)
        .unwrap()
}

impl Drop for RuntimePairV1 {
    fn drop(&mut self) {
        for host in [&self.mac, &self.windows] {
            if let Some(mut server) = host.runtime.active_servers.lock().remove(ROOM) {
                if let Some(shutdown) = server.shutdown.take() {
                    let _ = shutdown.send(());
                }
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The failure seen on real devices: every Codex availability check left
/// one event in each Host's Room Control inbox, which nothing removed, so
/// after 64 checks every later check (and every Run or Continue, which
/// checks first) failed with "Room control inbox is full" until a restart.
/// A UI polling every few seconds must be able to check indefinitely.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn five_hundred_codex_availability_checks_never_wedge_the_channel() {
    let pair = RuntimePairV1::new().await;
    for check in 1..=500 {
        // Paced like a polling UI (every 3 s), well inside every rate limit.
        pair.advance(3);
        if let Err(error) = pair.mac_checks_windows_capabilities().await {
            panic!("check {check} failed: {}", error.message());
        }
    }
    // Nothing piled up: capability events are answered or recorded and
    // never kept; the replay window stays at its bound.
    let windows = pair.diagnostics(&pair.windows);
    let mac = pair.diagnostics(&pair.mac);
    assert_eq!(windows["historyDepth"], 0);
    assert_eq!(mac["historyDepth"], 0);
    assert_eq!(accepted(&windows, "capability_query"), 500, "500 queries");
    assert_eq!(accepted(&mac, "capability_answer"), 500, "500 answers");
    assert!(windows["classes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|class| class["refused"].as_array().unwrap().is_empty()));
    assert!(windows["replayWindow"].as_u64().unwrap() <= windows["replayLimit"].as_u64().unwrap());
    assert!(windows["lastRefusal"].is_null() && mac["lastOutboundFailure"].is_null());
}

/// The acceptance flow end to end over the real channel: Windows shares a
/// folder inside the Bridge, the Mac sees it and continues the thread, the
/// Windows user accepts, Codex continues the same thread once, and the Mac
/// learns the outcome from Windows's own status.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shared_thread_is_continued_once_and_the_mac_learns_the_outcome() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    let shares = pair.mac_lists_shares().await.unwrap();
    assert_eq!(shares.scopes.len(), 1);
    let scope = shares.scopes[0].scope_ref.clone();
    assert!(shares.scopes[0].read_sessions && shares.scopes[0].agent_requests);

    let queued = pair.mac_continues(&scope).await.unwrap();
    assert_eq!(queued.state, NativeAgentTaskStateV1::Queued);
    pair.windows_review_appears(&queued.task_id).await;
    assert_eq!(codex.turn_starts(), 0, "nothing runs before Accept");
    pair.windows_accepts(&queued.task_id).unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    assert_eq!(codex.turn_starts(), 1);
    assert!(
        pair.windows_accepts(&queued.task_id).is_err(),
        "Accept applies once"
    );
}

/// The Mac picks Windows's Codex model by name: the list comes from
/// Windows's own Codex, over the real channel; the chosen model and effort reach Windows's `turn/start` in the
/// same thread after Accept; a model Windows's Codex does not list is
/// refused there with nothing sent, and the Mac learns why.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_mac_runs_a_codex_model_windows_lists_and_nothing_it_does_not() {
    use crate::native_agent::{NativeAgentTaskStateV1, NativeSessionOptionsV1};
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    // Windows's Codex, not this machine's, answers `model/list`.
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(&codex.program);
    // (Without Agent requests the answer is `not_authorized`:
    // `a_hosts_models_go_only_to_a_device_that_may_run_agents_there`.)
    pair.windows_shares(&codex, true, true).await;
    let listed = pair.mac_asks_codex_models().await.unwrap();
    let catalogs = listed.models.expect("Windows's models");
    assert_eq!(catalogs.len(), 1);
    assert_eq!(
        catalogs[0].agent,
        crate::native_agent::sessions::PROVIDER_CODEX
    );
    assert_eq!(catalogs[0].models[0].id, "gpt-6-luna");
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();

    let chosen = NativeSessionOptionsV1 {
        model: Some("gpt-6-luna".into()),
        effort: Some("low".into()),
    };
    let queued = pair.mac_continues_with(&scope, &chosen).await.unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    assert_eq!(codex.turn_starts(), 0, "nothing runs before Accept");
    pair.windows_accepts(&queued.task_id).unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    let turn = codex.turn_start_lines().pop().unwrap();
    assert!(
        turn.contains(r#""model":"gpt-6-luna""#) && turn.contains(r#""effort":"low""#),
        "{turn}"
    );
    assert!(turn.contains(THREAD));

    let unknown = NativeSessionOptionsV1 {
        model: Some("not-on-windows".into()),
        effort: None,
    };
    let queued = pair.mac_continues_with(&scope, &unknown).await.unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    pair.windows_accepts(&queued.task_id).unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Failed, "{ended:?}");
    assert_eq!(ended.code.as_deref(), Some("native_agent_start_failed"));
    assert!(
        ended
            .result
            .as_deref()
            .unwrap_or_default()
            .contains("does not list the model"),
        "{ended:?}"
    );
    assert_eq!(codex.turn_starts(), 1, "nothing more was sent");
}

/// Claude Code on Windows, driven from the Mac over the real channel with
/// the same product model as Codex: Windows shares a folder; the Mac starts
/// a new Claude Code conversation there and continues an existing session
/// with an effort its user chose. Every run waits for Windows's Accept, runs
/// once, in Windows's own folder and session, and the Mac learns each
/// outcome from Windows's status. A denied request and a session another
/// Claude Code process holds run nothing.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn windows_claude_code_runs_and_continues_for_the_mac_only_after_accept() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    // Capability discovery also probes Codex. Keep that probe on the
    // fixture here so this test needs no installed app-server.
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(&codex.program);
    let claude = crate::native_agent::PairClaudeFixtureV1::install(
        &mut pair.windows.runtime.native_agents.lock(),
        &codex.workspace,
    );
    let transcript = claude.existing_session();
    pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let invoke = |capability: &'static str, input| {
        crate::commands::invoke_remote_native_capability(
            pair.mac.runtime.clone(),
            ROOM.into(),
            pair.windows.route_ref(),
            pair.windows.host_ref().as_str().into(),
            capability.into(),
            input,
        )
    };

    // A new conversation in the shared folder.
    let queued = invoke(
        crate::native_agent::CLAUDE_CODE_CONVERSATION_CAPABILITY,
        crate::native_agent::claude_code_conversation_peer_input(
            &scope,
            "Say hi",
            true,
            &crate::native_agent::NativeSessionOptionsV1 {
                model: Some("sonnet".into()),
                effort: None,
            },
        )
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(queued.state, NativeAgentTaskStateV1::Queued);
    pair.windows_review_appears(&queued.task_id).await;
    assert!(claude.runs().is_empty(), "nothing runs before Accept");
    pair.windows_accepts(&queued.task_id).unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    assert_eq!(claude.runs().len(), 1);
    assert!(claude.runs()[0].contains("--session-id"), "a new session");
    assert!(
        claude.runs()[0].ends_with("--model sonnet"),
        "the Mac's choice reaches Windows's Claude Code: {:?}",
        claude.runs()
    );

    // The existing session, continued in place with the chosen effort.
    let options = crate::native_agent::NativeSessionOptionsV1 {
        model: None,
        effort: Some("low".into()),
    };
    let continue_input = || {
        crate::native_agent::claude_code_session_peer_input(
            &scope,
            crate::native_agent::PAIR_EXISTING_SESSION,
            "What word?",
            Some("a-1"),
            &options,
        )
        .unwrap()
    };
    let queued = invoke(
        crate::native_agent::CLAUDE_CODE_SESSION_CAPABILITY,
        continue_input(),
    )
    .await
    .unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    pair.windows_accepts(&queued.task_id).unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    let runs = claude.runs();
    assert_eq!(runs.len(), 2);
    assert!(
        runs[1].contains(&format!(
            "--resume {}",
            crate::native_agent::PAIR_EXISTING_SESSION
        )) && runs[1].contains("--effort low"),
        "{runs:?}"
    );
    assert!(std::fs::read_to_string(&transcript)
        .unwrap()
        .contains("What word?"));

    // Denied: nothing runs, and the Mac learns it.
    let queued = invoke(
        crate::native_agent::CLAUDE_CODE_CONVERSATION_CAPABILITY,
        crate::native_agent::claude_code_conversation_peer_input(
            &scope,
            "Again",
            true,
            &crate::native_agent::NativeSessionOptionsV1::default(),
        )
        .unwrap(),
    )
    .await
    .unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    pair.windows
        .runtime
        .native_agents
        .lock()
        .deny_invocation_review(&queued.task_id, storage::now_ts())
        .unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(
        ended.code.as_deref(),
        Some("native_agent_admission_denied"),
        "{ended:?}"
    );
    assert_eq!(claude.runs().len(), 2);

    // Held by another Claude Code process: accepted, but nothing is sent.
    // The session has moved on since (the marker is now the last reply).
    claude.hold_existing();
    let marker = crate::native_agent::sessions::claude_transcript_marker(&transcript).unwrap();
    let queued = invoke(
        crate::native_agent::CLAUDE_CODE_SESSION_CAPABILITY,
        crate::native_agent::claude_code_session_peer_input(
            &scope,
            crate::native_agent::PAIR_EXISTING_SESSION,
            "Once more",
            Some(&marker),
            &options,
        )
        .unwrap(),
    )
    .await
    .unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    pair.windows_accepts(&queued.task_id).unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(
        ended.code.as_deref(),
        Some("native_agent_start_failed"),
        "{ended:?}"
    );
    assert_eq!(claude.runs().len(), 2, "nothing was sent");
    claude.release_existing();

    // A peer that names a path, or a folder not shared with it, is refused
    // before anything is queued on Windows.
    let refused = invoke(
        crate::native_agent::CLAUDE_CODE_CONVERSATION_CAPABILITY,
        crate::native_agent::claude_code_conversation_peer_input(
            "scope:ffffffffffffffff",
            "x",
            true,
            &crate::native_agent::NativeSessionOptionsV1::default(),
        )
        .unwrap(),
    )
    .await;
    if let Ok(status) = refused {
        assert_eq!(status.state, NativeAgentTaskStateV1::Failed, "{status:?}");
    }
    assert!(pair.windows_reviews().is_empty());
    assert_eq!(claude.runs().len(), 2);
}

/// The Mac records a continuation as queued, then finds the Windows session
/// gone before it can send it: nothing was sent, so the task ends as not
/// delivered, which the Mac shows and keeps; it is never left queued with
/// nobody to answer it, and its identity is not reused.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_never_sent_ends_as_not_delivered_instead_of_staying_queued() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let input = crate::native_agent::codex_thread_peer_input(
        &scope,
        THREAD,
        "Reply with the word ok",
        Some(MARKER),
        &crate::native_agent::NativeSessionOptionsV1::default(),
    )
    .unwrap();
    let task_id = "native-agent:never-sent";
    let windows = pair.windows.host_ref();
    let queued = pair
        .mac
        .runtime
        .native_agents
        .lock()
        .queue_bridge_remote_invocation(
            ROOM,
            task_id,
            windows.as_str(),
            crate::native_agent::CODEX_THREAD_CAPABILITY,
            &input,
        )
        .unwrap();
    assert_eq!(queued.state, NativeAgentTaskStateV1::Queued);
    let ended = crate::commands::send_native_invoke(
        pair.mac.runtime.clone(),
        ROOM,
        "peer-session-that-ended",
        task_id,
        serde_json::json!({}),
        queued,
    )
    .await
    .unwrap();
    assert_eq!(ended.state, NativeAgentTaskStateV1::Failed);
    assert_eq!(ended.code.as_deref(), Some("native_agent_not_delivered"));
    assert!(ended.result.unwrap().contains("nothing was sent"));
    // Windows never saw it, and nothing ran there.
    assert!(pair.windows_reviews().is_empty());
    assert_eq!(codex.turn_starts(), 0);
    // The Mac keeps the outcome; the same identity is not queued again.
    let mut mac = pair.mac.runtime.native_agents.lock();
    assert_eq!(
        mac.task_status(task_id).unwrap().code.as_deref(),
        Some("native_agent_not_delivered")
    );
    let again = mac
        .queue_bridge_remote_invocation(
            ROOM,
            task_id,
            windows.as_str(),
            crate::native_agent::CODEX_THREAD_CAPABILITY,
            &input,
        )
        .unwrap();
    assert_eq!(again.state, NativeAgentTaskStateV1::Failed);
}

/// Session and share queries as often as every two seconds, for 200 rounds,
/// each with its identity presentation: nothing is refused or kept.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn session_and_share_queries_at_high_frequency_stay_answered() {
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, false).await;
    for round in 1..=200 {
        pair.advance(2);
        let answer = pair
            .mac_lists_shares()
            .await
            .unwrap_or_else(|error| panic!("round {round}: {}", error.message()));
        assert_eq!(answer.scopes.len(), 1, "round {round}");
        assert!(answer.scopes[0].read_sessions && !answer.scopes[0].agent_requests);
    }
    let windows = pair.diagnostics(&pair.windows);
    assert_eq!(
        accepted(&windows, "native_agent"),
        401,
        "one identity to share, then 200 identities and 200 queries"
    );
    assert_eq!(refused(&windows, "native_agent", "rate_limited"), 0);
    assert_eq!(windows["historyDepth"], 0);
}

/// Capability checks both ways, share queries and continuations, all at
/// once, for 100 rounds. Every continuation waits for Accept and runs
/// exactly once; every check is answered.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn mixed_traffic_in_both_directions_with_continuations() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let mut continued = 0;
    for round in 1..=100 {
        pair.advance(3);
        let (to_windows, to_mac, shares) = tokio::join!(
            pair.mac_checks_windows_capabilities(),
            pair.windows_checks_mac_capabilities(),
            pair.mac_lists_shares(),
        );
        for (direction, outcome) in [
            ("to Windows", to_windows.map(|_| ())),
            ("to the Mac", to_mac.map(|_| ())),
            ("shares", shares.map(|_| ())),
        ] {
            if let Err(error) = outcome {
                panic!("round {round}, {direction}: {}", error.message());
            }
        }
        if round % 25 == 0 {
            let queued = pair.mac_continues(&scope).await.unwrap();
            pair.windows_review_appears(&queued.task_id).await;
            pair.windows_accepts(&queued.task_id).unwrap();
            let ended = pair.mac_task_ends(&queued.task_id).await;
            assert_eq!(
                ended.state,
                NativeAgentTaskStateV1::Completed,
                "round {round}: {ended:?}"
            );
            continued += 1;
            assert_eq!(
                codex.turn_starts(),
                continued,
                "each continuation runs once"
            );
        }
    }
    for host in [&pair.mac, &pair.windows] {
        let diagnostics = pair.diagnostics(host);
        assert_eq!(diagnostics["historyDepth"], 0, "{}", host.name);
        assert!(
            diagnostics["lastRefusal"].is_null(),
            "{}: {}",
            host.name,
            diagnostics["lastRefusal"]
        );
    }
}

/// A burst far beyond the capability budget, with no time passing on the
/// rate limiter: the excess is refused before Windows acts on it (typed
/// `rate_limited`, retried by the sender while there is time), other
/// classes are untouched, and the channel recovers by itself.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn a_burst_beyond_the_budget_is_refused_cleanly_and_recovers() {
    let pair = Arc::new(RuntimePairV1::new().await);
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    let checks = (0..40)
        .map(|_| {
            let pair = pair.clone();
            tokio::spawn(async move { pair.mac_checks_windows_capabilities().await })
        })
        .collect::<Vec<_>>();
    // Meanwhile a running task's own class is not starved.
    if let Err(error) = pair.mac_lists_shares().await {
        panic!("shares during the burst: {}", error.message());
    }
    let mut answered = 0;
    for check in checks {
        match check.await.unwrap() {
            Ok(_) => answered += 1,
            Err(error) => assert!(
                matches!(
                    crate::room_control::delivery_failure(&error),
                    crate::room_control::ControlDeliveryFailureV1::RateLimited
                ) || matches!(error, crate::error::AppError::Timeout(_)),
                "{}",
                error.message()
            ),
        }
    }
    assert!(answered >= 12, "at least the burst budget: {answered}");
    let windows = pair.diagnostics(&pair.windows);
    assert!(refused(&windows, "capability_query", "rate_limited") > 0);
    assert_eq!(refused(&windows, "native_agent", "rate_limited"), 0);
    // Every refusal came before Windows acted: one answer per accepted
    // query, and the Mac refused none of the answers to its own burst.
    // Windows answers off the request path (`room_control`: built and sent
    // in a spawned task, with up to 5 s of delivery retries), and a check
    // returns as soon as any answer fills the shared projection, so answers
    // to the last accepted queries can still be on their way when every
    // check has returned. Count once they have landed (bounded); a lost or
    // extra answer still fails the comparison.
    let settle_by = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let (mac, windows) = loop {
        let windows = pair.diagnostics(&pair.windows);
        let mac = pair.diagnostics(&pair.mac);
        if accepted(&mac, "capability_answer") >= accepted(&windows, "capability_query")
            || std::time::Instant::now() >= settle_by
        {
            break (mac, windows);
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert_eq!(
        accepted(&mac, "capability_answer"),
        accepted(&windows, "capability_query"),
        "mac: {mac:#}\nwindows: {windows:#}"
    );
    assert_eq!(refused(&mac, "capability_answer", "rate_limited"), 0);
    // A minute later the budget is back, and the backpressure run ends.
    pair.advance(61);
    pair.mac_checks_windows_capabilities().await.unwrap();
    let windows = pair.diagnostics(&pair.windows);
    let capability = windows["classes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|class| class["class"] == "capability_query")
        .unwrap();
    assert!(capability["backpressureSince"].is_null());
}

/// The same event twice: the second is refused as a replay and Windows
/// answers once. An event refused after admission (invalid content) leaves
/// no replay trace: sent again, it is judged again, not called a replay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn duplicates_have_no_second_effect_and_refusals_leave_no_trace() {
    let pair = RuntimePairV1::new().await;
    let context = super::room_control_session_context_for_peer(
        &pair.mac.runtime,
        ROOM,
        &pair.windows.route_ref(),
    )
    .unwrap();
    let route = Some(super::selected_peer_route(ROOM, &pair.windows.route_ref()));
    let query = super::peer_capability_event(
        "peer_capability.query",
        serde_json::json!({
            "schemaVersion": crate::peer_capabilities::PEER_CAPABILITY_SCHEMA,
            "peerSessionId": context.peer_route_ref,
            "capabilityIds": [],
        }),
        &context,
    )
    .unwrap();
    let first =
        super::prepare_room_control_event(&pair.mac.runtime, ROOM, query.clone(), route.clone())
            .unwrap();
    let second =
        super::prepare_room_control_event(&pair.mac.runtime, ROOM, query, route.clone()).unwrap();
    super::deliver_prepared_room_control_event(first)
        .await
        .unwrap();
    let replay = super::deliver_prepared_room_control_event(second)
        .await
        .unwrap_err();
    assert_eq!(
        super::delivery_failure(&replay),
        super::ControlDeliveryFailureV1::Replayed
    );
    // The first is answered and the replay refused; then nothing more.
    assert!(
        crate::test_wait::until_async(|| {
            let windows = pair.diagnostics(&pair.windows);
            refused(&windows, "capability_query", "event_replayed") == 1
                && accepted(&pair.diagnostics(&pair.mac), "capability_answer") == 1
        })
        .await,
        "the query was never answered"
    );
    let windows = pair.diagnostics(&pair.windows);
    assert_eq!(accepted(&windows, "capability_query"), 1);
    assert_eq!(refused(&windows, "capability_query", "event_replayed"), 1);
    assert_eq!(
        accepted(&pair.diagnostics(&pair.mac), "capability_answer"),
        1,
        "one answer"
    );

    // Well formed, so the sender's own checks pass, but for a route
    // Windows does not hold: Windows refuses it after admission.
    let stray = super::local_peer_capability_response_projection(
        &pair.mac.runtime,
        "route-elsewhere",
        storage::now_ts(),
        &[],
    )
    .unwrap();
    let invalid = super::peer_capability_event(
        "peer_capability.response",
        serde_json::to_value(stray).unwrap(),
        &context,
    )
    .unwrap();
    for _ in 0..2 {
        let prepared = super::prepare_room_control_event(
            &pair.mac.runtime,
            ROOM,
            invalid.clone(),
            route.clone(),
        )
        .unwrap();
        let refusal = super::deliver_prepared_room_control_event(prepared)
            .await
            .unwrap_err();
        assert_ne!(
            super::delivery_failure(&refusal),
            super::ControlDeliveryFailureV1::Replayed,
            "judged again"
        );
    }
    assert_eq!(
        refused(
            &pair.diagnostics(&pair.windows),
            "capability_answer",
            "refused_after_admission"
        ),
        2
    );
}

/// Review capacity under pressure: the ninth waiting request is refused
/// before anything is queued (the Mac records a definite non-start), no
/// waiting Review is dropped, and each Accept or Deny applies once.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn review_capacity_and_single_decisions_under_pressure() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = Arc::new(RuntimePairV1::new().await);
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let mut waiting = Vec::new();
    for _ in 0..8 {
        pair.advance(2);
        let queued = pair.mac_continues(&scope).await.unwrap();
        pair.windows_review_appears(&queued.task_id).await;
        waiting.push(queued.task_id);
    }
    pair.advance(2);
    let ninth = pair.mac_continues(&scope).await.unwrap();
    assert_eq!(ninth.state, NativeAgentTaskStateV1::Failed, "{ninth:?}");
    assert_eq!(ninth.code.as_deref(), Some("native_agent_not_delivered"));
    assert_eq!(
        pair.windows_reviews().len(),
        8,
        "no waiting Review was dropped"
    );
    assert_eq!(
        pair.diagnostics(&pair.windows)["nativeReviews"]["pending"],
        8
    );

    // Two Accepts of one Review at the same time: exactly one applies.
    let first = waiting[0].clone();
    let racers = (0..2)
        .map(|_| {
            let pair = pair.clone();
            let task = first.clone();
            tokio::task::spawn_blocking(move || pair.windows_accepts(&task).is_ok())
        })
        .collect::<Vec<_>>();
    let mut applied = 0;
    for racer in racers {
        applied += usize::from(racer.await.unwrap());
    }
    assert_eq!(applied, 1);
    assert_eq!(
        pair.mac_task_ends(&first).await.state,
        NativeAgentTaskStateV1::Completed
    );
    // Deny once; a second Deny or a later Accept finds nothing.
    let denied = waiting[1].clone();
    {
        let mut agents = pair.windows.runtime.native_agents.lock();
        agents
            .deny_invocation_review(&denied, storage::now_ts())
            .unwrap();
        assert!(agents
            .deny_invocation_review(&denied, storage::now_ts())
            .is_err());
    }
    assert!(pair.windows_accepts(&denied).is_err());
    assert_eq!(
        pair.mac_task_ends(&denied).await.state,
        NativeAgentTaskStateV1::Failed
    );
    assert_eq!(codex.turn_starts(), 1, "only the accepted one ran");
    // Capacity is back: a new request is held for Review again.
    pair.advance(2);
    let later = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&later.task_id).await;
}

/// A Room Repair or a restart of Windows's room server (new port and key):
/// checks carry on once the Mac learns the new endpoint, identity is shown
/// again for the new session, and a Review waiting from the old session
/// can no longer be accepted, so nothing runs from it.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn restart_and_reconnect_keep_the_channel_and_the_rules() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let mut pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    for _ in 0..100 {
        pair.advance(3);
        pair.mac_checks_windows_capabilities().await.unwrap();
    }
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let stale = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&stale.task_id).await;

    pair.restart_windows_server().await;
    for _ in 0..100 {
        pair.advance(3);
        pair.mac_checks_windows_capabilities().await.unwrap();
    }
    // The share survives; the Mac shows itself to the new session.
    let shares = pair.mac_lists_shares().await.unwrap();
    assert_eq!(shares.scopes[0].scope_ref, scope);
    assert!(
        pair.windows_accepts(&stale.task_id).is_err(),
        "a Review of the old session"
    );
    assert_eq!(codex.turn_starts(), 0);
    // A fresh request in the new session runs once.
    let fresh = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&fresh.task_id).await;
    pair.windows_accepts(&fresh.task_id).unwrap();
    assert_eq!(
        pair.mac_task_ends(&fresh.task_id).await.state,
        NativeAgentTaskStateV1::Completed
    );
    assert_eq!(codex.turn_starts(), 1);
}

/// Stopping the share or turning Agent requests off while a Review waits
/// makes its Accept start nothing; revoking the Mac's trust refuses its
/// next request before anything is queued; Burn ends the channel without
/// leaving anything waiting.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn revocation_stop_sharing_and_burn_end_access_even_for_a_waiting_review() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    let share = pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();

    let waiting = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&waiting.task_id).await;
    crate::session_read_access::stop_sharing(&pair.windows.runtime.paths, &share.grant_id).unwrap();
    assert!(pair.windows_accepts(&waiting.task_id).is_err());
    let ended = pair.mac_task_ends(&waiting.task_id).await;
    assert_eq!(
        (ended.state, ended.code.as_deref()),
        (
            NativeAgentTaskStateV1::Failed,
            Some("native_agent_admission_revoked")
        )
    );

    let share = pair.windows_shares(&codex, true, true).await;
    pair.advance(2);
    let waiting = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&waiting.task_id).await;
    crate::session_read_access::update_share(
        &pair.windows.runtime.paths,
        &crate::session_read_access::UpdateWorkspaceShareV1 {
            grant_id: share.grant_id.clone(),
            read_sessions: true,
            share_excerpts: false,
            agent_requests: false,
            agent_reads: false,
            duration_hours: None,
        },
        storage::now_ts(),
    )
    .unwrap();
    assert!(
        pair.windows_accepts(&waiting.task_id).is_err(),
        "Agent requests turned off"
    );
    assert_eq!(codex.turn_starts(), 0, "nothing ran from either Review");

    // Trust revoked: the next request is refused before anything is queued.
    let mac = pair
        .windows_sees_mac()
        .into_iter()
        .find(|device| device.binding.bridge_id == ROOM)
        .unwrap();
    crate::device_trust::revoke_device(&pair.windows.runtime.paths, &mac.fingerprint).unwrap();
    pair.advance(2);
    let refused_request = pair.mac_continues(&scope).await.unwrap();
    assert_eq!(
        (refused_request.state, refused_request.code.as_deref()),
        (
            NativeAgentTaskStateV1::Failed,
            Some("native_agent_not_delivered")
        )
    );
    assert!(pair.mac_lists_shares().await.unwrap().scopes.is_empty());

    // Burn on Windows: the channel ends at once, nothing waits for it.
    crate::commands::purge_bridge_runtime_authority(&pair.windows.runtime, ROOM).unwrap();
    storage::cut_off_bridge_authority(&pair.windows.runtime.paths, ROOM).unwrap();
    let after_burn = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        pair.mac_checks_windows_capabilities(),
    )
    .await;
    assert!(
        matches!(after_burn, Ok(Err(_))),
        "refused promptly after Burn"
    );
    assert!(pair.windows_reviews().is_empty());
    assert_eq!(codex.turn_starts(), 0);
}

/// After a long session of polling (300 checks and 300 share queries), a
/// continuation is still admitted, accepted, run once and reported.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_long_polling_a_continuation_still_runs() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    for _ in 0..300 {
        pair.advance(3);
        pair.mac_checks_windows_capabilities().await.unwrap();
        pair.mac_lists_shares().await.unwrap();
    }
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let queued = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    pair.windows_accepts(&queued.task_id).unwrap();
    assert_eq!(
        pair.mac_task_ends(&queued.task_id).await.state,
        NativeAgentTaskStateV1::Completed
    );
    assert_eq!(codex.turn_starts(), 1);
}

/// Continue with… to another device: the Mac's user continues a Mac
/// session with Claude Code in a folder Windows shares. The grant stays on
/// the Mac; Windows binds the Source tools for that one turn, and every
/// read goes back over the Bridge to the Mac, which answers from its own
/// grant only while that task is in flight there, with its paths redacted.
/// Detaching on the Mac stops reads at once; the turn's end stops them on
/// both devices.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_turn_on_windows_reads_a_mac_session_only_through_the_macs_grant() {
    use crate::native_agent::sessions::PROVIDER_CLAUDE_CODE;
    use crate::native_agent::NativeAgentTaskStateV1;
    use crate::sources::{SourceInputV1, SourceLocationV1, ToolArgsV1};
    let pair = RuntimePairV1::new().await;
    // As the app does: each device follows the ends of the turns it runs.
    crate::runs::start_listener(&pair.mac.runtime);
    crate::runs::start_listener(&pair.windows.runtime);
    let codex = install_windows_codex(&pair);
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(&codex.program);
    let claude = crate::native_agent::PairClaudeFixtureV1::install(
        &mut pair.windows.runtime.native_agents.lock(),
        &codex.workspace,
    );
    pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();

    // The Mac's own Claude Code session, in a folder of the Mac.
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/pastey-test-rc-pair")
        .join(uuid::Uuid::new_v4().to_string())
        .join("scheduler");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let config = pair.root.join("mac-claude");
    let projects = crate::native_agent::sessions::claude::project_dir_for_tests(&config, &folder);
    std::fs::create_dir_all(&projects).unwrap();
    let session = "5a5a5a5a-1111-4222-8333-444444444444";
    let cwd = folder.to_string_lossy().into_owned();
    std::fs::write(
        projects.join(format!("{session}.jsonl")),
        format!(
            "{}\n{}\n",
            serde_json::json!({"type": "user", "uuid": "u1", "cwd": cwd, "timestamp": "2026-12-09T10:00:00Z",
                "message": {"role": "user", "content": "Add a cron parser"}}),
            serde_json::json!({"type": "assistant", "uuid": "a1", "cwd": cwd, "timestamp": "2026-12-09T10:00:09Z",
                "message": {"role": "assistant", "content": [{"type": "text", "text": format!("Parser half done in {cwd}/cron.rs")}], "stop_reason": "end_turn"}}),
        ),
    )
    .unwrap();
    pair.mac
        .runtime
        .native_agents
        .lock()
        .read_claude_sessions_at_for_test(&config);
    let mac_host = pair.mac.host_ref();
    let windows_host = pair.windows.host_ref();
    let key = crate::sources::conversation_key("continued-on-windows").unwrap();
    let source = SourceInputV1 {
        provider: PROVIDER_CLAUDE_CODE.into(),
        session_id: session.into(),
        title: "Add a cron parser".into(),
        location: SourceLocationV1::Local {
            folder: cwd.clone(),
        },
    };
    pair.mac
        .runtime
        .sources
        .continue_with(
            &pair.mac.runtime.paths,
            &key,
            source.clone(),
            PROVIDER_CLAUDE_CODE,
            "folder \"PasteySessionTest\" on Windows",
        )
        .unwrap();

    let queued = crate::commands::start_remote_claude_code_turn(
        pair.mac.runtime.clone(),
        ROOM.into(),
        pair.windows.route_ref(),
        windows_host.as_str().into(),
        scope.clone(),
        "Finish the parser".into(),
        false,
        None,
        Some("continued-on-windows".into()),
    )
    .await
    .unwrap();
    assert_eq!(queued.state, NativeAgentTaskStateV1::Queued);
    pair.windows_review_appears(&queued.task_id).await;
    assert_eq!(
        pair.windows.runtime.sources.relayed_tasks_for_test(),
        [queued.task_id.clone()]
    );

    let read = |task: String, tool: &'static str, source: Option<&'static str>| {
        let windows = pair.windows.runtime.clone();
        let mac_host = mac_host.as_str().to_owned();
        async move {
            let args = ToolArgsV1 {
                source: source.map(str::to_owned),
                ..ToolArgsV1::default()
            };
            crate::commands::relay_source_read(&windows, ROOM, &mac_host, &task, tool, &args).await
        }
    };
    // Through the Mac, from the Mac's grant: the session's own turns, its
    // folder said as `.`.
    let outline = read(queued.task_id.clone(), "outline", Some("S1"))
        .await
        .unwrap();
    assert!(
        outline.contains("1 turn(s)") && outline.contains("Add a cron parser"),
        "{outline}"
    );
    let reply = read(queued.task_id.clone(), "read", None).await.unwrap();
    assert!(reply.contains("Name a `source`"), "{reply}");
    let listed = read(queued.task_id.clone(), "sources", None).await.unwrap();
    assert!(
        listed.contains("S1: Claude Code session \"Add a cron parser\""),
        "{listed}"
    );
    let args = ToolArgsV1 {
        source: Some("S1".into()),
        turn: Some(1),
        part: Some("reply".into()),
        ..ToolArgsV1::default()
    };
    let full = crate::commands::relay_source_read(
        &pair.windows.runtime,
        ROOM,
        mac_host.as_str(),
        &queued.task_id,
        "read",
        &args,
    )
    .await
    .unwrap();
    assert!(full.contains("Parser half done in ./cron.rs"), "{full}");
    assert!(
        !full.contains(&cwd),
        "the Mac's folder never leaves it: {full}"
    );
    // Not a task the Mac sent there: nothing.
    let other = read("native-agent:not-sent".into(), "outline", Some("S1")).await;
    assert!(other.unwrap_err().contains("no longer lets it read"));
    // Detached on the Mac: reads stop at once.
    pair.mac.runtime.sources.detach(&key, Some("S1")).unwrap();
    let detached = read(queued.task_id.clone(), "outline", Some("S1"))
        .await
        .unwrap();
    assert!(detached.contains("No sessions are attached"), "{detached}");
    pair.mac
        .runtime
        .sources
        .attach(&pair.mac.runtime.paths, &key, source)
        .unwrap();

    // Accepted: Claude Code runs once on Windows, with the Source tools.
    pair.windows_accepts(&queued.task_id).unwrap();
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    let runs = claude.runs();
    assert_eq!(runs.len(), 1);
    assert!(
        runs[0].contains("--mcp-config") && runs[0].contains("mcp__maris__outline"),
        "{runs:?}"
    );

    // Ended: neither device answers for it any more.
    for _ in 0..200 {
        if pair
            .windows
            .runtime
            .sources
            .relayed_tasks_for_test()
            .is_empty()
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(pair
        .windows
        .runtime
        .sources
        .relayed_tasks_for_test()
        .is_empty());
    let after = read(queued.task_id.clone(), "outline", Some("S1")).await;
    assert!(after.is_err(), "{after:?}");
    // The lineage stays on the Mac, for both sessions' views.
    let lineage = pair
        .mac
        .runtime
        .sources
        .session_lineage(PROVIDER_CLAUDE_CODE, session, None);
    assert_eq!(lineage.continued_in.len(), 1);
    assert_eq!(
        lineage.continued_in[0].place,
        "folder \"PasteySessionTest\" on Windows"
    );
    // Windows tells the Mac, and only the Mac, which session it ran in.
    let named = crate::commands::learn_remote_task_session(&pair.mac.runtime, &queued.task_id)
        .await
        .expect("named");
    assert_eq!(named.provider, PROVIDER_CLAUDE_CODE);
    let windows_lineage = pair.mac.runtime.sources.session_lineage(
        PROVIDER_CLAUDE_CODE,
        &named.session_id,
        Some(windows_host.as_str()),
    );
    assert_eq!(
        windows_lineage.continues.len(),
        1,
        "the conversation on Windows continues the Mac's session"
    );
    assert_eq!(windows_lineage.continues[0].source.session_id, session);
    assert!(pair
        .mac
        .runtime
        .sources
        .session_lineage(PROVIDER_CLAUDE_CODE, &named.session_id, None)
        .continues
        .is_empty());
    assert!(pair.mac.runtime.sources.session_matches(
        &key,
        &named.session_id,
        Some(windows_host.as_str())
    ));
    assert!(!pair.mac.runtime.sources.session_matches(
        &key,
        "another-session",
        Some(windows_host.as_str())
    ));
    // Windows answers no other task, and no device for the Mac's task.
    assert!(pair
        .windows
        .runtime
        .native_agents
        .lock()
        .peer_task_native_session(&queued.task_id, ROOM, mac_host.as_str())
        .is_some());
    assert!(pair
        .windows
        .runtime
        .native_agents
        .lock()
        .peer_task_native_session(&queued.task_id, ROOM, "host:someone-else")
        .is_none());
    assert!(pair
        .windows
        .runtime
        .native_agents
        .lock()
        .peer_task_native_session(&queued.task_id, "another-bridge", mac_host.as_str())
        .is_none());
    assert!(
        pair.windows
            .runtime
            .native_agents
            .lock()
            .local_task_native_session(&queued.task_id)
            .is_none(),
        "not Windows's own renderer's"
    );
}

/// A Source on another device: a turn on the Mac reads a Windows session
/// only while Windows's share lets Agents read sessions ("Sessions" alone
/// is not enough), and the answer names Windows's folder `.`.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mac_turn_reads_a_windows_session_only_while_windows_lets_agents_read() {
    use crate::native_agent::sessions::PROVIDER_CLAUDE_CODE;
    use crate::sources::ToolArgsV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(&codex.program);
    let claude = crate::native_agent::PairClaudeFixtureV1::install(
        &mut pair.windows.runtime.native_agents.lock(),
        &codex.workspace,
    );
    claude.existing_session();
    pair.windows
        .runtime
        .native_agents
        .lock()
        .read_claude_sessions_at_for_test(&claude.config());
    let share = pair.windows_shares(&codex, true, false).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let windows_host = pair.windows.host_ref();
    let read = |part: Option<&'static str>| {
        let mac = pair.mac.runtime.clone();
        let (host, scope) = (windows_host.as_str().to_owned(), scope.clone());
        async move {
            let (tool, args) = match part {
                Some(part) => (
                    "read",
                    ToolArgsV1 {
                        turn: Some(1),
                        part: Some(part.into()),
                        ..ToolArgsV1::default()
                    },
                ),
                None => ("outline", ToolArgsV1::default()),
            };
            crate::commands::remote_source_read(
                &mac,
                ROOM,
                &host,
                &scope,
                PROVIDER_CLAUDE_CODE,
                crate::native_agent::PAIR_EXISTING_SESSION,
                tool,
                &args,
            )
            .await
        }
    };
    let agents_may_read = |on: bool| {
        crate::session_read_access::update_share(
            &pair.windows.runtime.paths,
            &crate::session_read_access::UpdateWorkspaceShareV1 {
                grant_id: share.grant_id.clone(),
                read_sessions: true,
                share_excerpts: false,
                agent_requests: false,
                agent_reads: on,
                duration_hours: None,
            },
            storage::now_ts(),
        )
        .unwrap();
    };

    assert!(
        read(None)
            .await
            .unwrap_err()
            .contains("no longer lets Agents"),
        "Sessions alone is not enough"
    );
    agents_may_read(true);
    let outline = read(None).await.unwrap();
    assert!(
        outline.contains("1 turn(s)") && outline.contains("Remember PELICAN"),
        "{outline}"
    );
    let prompt = read(Some("all")).await.unwrap();
    assert!(
        prompt.contains("Remember PELICAN") && prompt.contains("OK"),
        "{prompt}"
    );
    agents_may_read(false);
    assert!(read(None).await.is_err(), "turned off: reads stop at once");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "uses signed-in Agent quota and two synthetic native sessions"]
async fn live_cross_provider_sources() {
    use crate::sources::{
        conversation_key, ConversationPlaceV1, SourceInputV1, SourceLocationV1, SourceToolsV1,
    };
    use std::process::Command;
    let pair = RuntimePairV1::new().await;
    let host = &pair.mac.runtime;
    let folder = std::fs::canonicalize(std::env::var("MARIS_TEST_FOLDER").unwrap()).unwrap();
    let cwd = folder.to_string_lossy().to_string();
    let program = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("pastey");
    assert!(program.is_file());
    host.sources.set_tools_program_for_test(program);
    for (from, to, id, expected) in [
        (
            "claude_code",
            "codex",
            "MARIS_TEST_CLAUDE",
            "MARIS_CLAUDE_TOKEN",
        ),
        (
            "codex",
            "claude_code",
            "MARIS_TEST_CODEX",
            "MARIS_CODEX_TOKEN",
        ),
    ] {
        let key = conversation_key(to).unwrap();
        let source = SourceInputV1 {
            provider: from.into(),
            session_id: std::env::var(id).unwrap(),
            title: "Synthetic continuity test".into(),
            location: SourceLocationV1::Local {
                folder: cwd.clone(),
            },
        };
        host.sources
            .continue_with(&host.paths, &key, source, to, "test folder")
            .unwrap();
        let place = ConversationPlaceV1::Local {
            folder: cwd.clone(),
        };
        let turn = host
            .sources
            .prepare_turn(host, &key, to, &place, true)
            .unwrap()
            .unwrap();
        host.sources.started(&turn, to);
        let receiver = |manual: bool| {
            let mut cmd = Command::new(if to == "codex" { "codex" } else { "claude" });
            if to == "codex" {
                cmd.args(["exec", "--skip-git-repo-check", "-s", "read-only", "--json"]);
                if !manual {
                    for option in turn.tools.codex_overrides() {
                        cmd.arg("-c").arg(option);
                    }
                }
            } else {
                cmd.args([
                    "-p",
                    "--verbose",
                    "--output-format",
                    "stream-json",
                    "--strict-mcp-config",
                ]);
                if !manual {
                    cmd.arg("--mcp-config")
                        .arg(&turn.tools.claude_config)
                        .arg("--allowedTools")
                        .arg(SourceToolsV1::claude_allowed_tools());
                }
                cmd.arg("--");
            }
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().starts_with("MARIS_") {
                    cmd.env_remove(name);
                }
            }
            cmd
        };
        if let Ok(base) = std::env::var("MARIS_AB_TRANSCRIPTS") {
            let recover = std::env::var("MARIS_AB_RECOVERY").as_deref() == Ok("1");
            let order = if recover {
                &[false, true][..]
            } else {
                &[false, true, true, false][..]
            };
            for &manual in order {
                let dir = pair.root.join(uuid::Uuid::new_v4().to_string());
                std::fs::create_dir(&dir).unwrap();
                if manual {
                    std::fs::copy(PathBuf::from(&base).join(from), dir.join("transcript.json"))
                        .unwrap();
                }
                let question = "Return only the final color, marble count, star count, total item count, and code word in that order separated by spaces. No punctuation.";
                let prompt = if manual {
                    format!("Read the two native messages in transcript.json with a read-only tool. {question}")
                } else {
                    format!(
                        "{}\nUse only the maris MCP tools. {question}",
                        turn.note.as_ref().unwrap()
                    )
                };
                if recover {
                    // Disposable, read-only puzzle only. Stop this test's own
                    // first CLI after the answer-bearing tool result, before
                    // accepting any final answer. Leave the grant in scope.
                    use std::io::{BufRead, BufReader};
                    let began = std::time::Instant::now();
                    let mut child = receiver(manual)
                        .current_dir(&dir)
                        .arg(&prompt)
                        .stdout(std::process::Stdio::piped())
                        .spawn()
                        .unwrap();
                    let stream = BufReader::new(child.stdout.take().unwrap());
                    let mut read = false;
                    for line in stream.lines().map_while(Result::ok) {
                        let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) else {
                            continue;
                        };
                        let result = event["type"] == "item.completed"
                            && matches!(
                                event["item"]["type"].as_str(),
                                Some("command_execution" | "mcp_tool_call")
                            )
                            || event["type"] == "user" && line.contains("tool_result");
                        if result && line.to_lowercase().contains("lime") {
                            read = true;
                            child.kill().unwrap();
                            break;
                        }
                    }
                    let exit = child.wait().unwrap();
                    assert!(
                        read && !exit.success(),
                        "no confirmed mid-read interruption for {from}"
                    );
                    eprintln!(
                        "interrupted {from} manual={manual} ms={}",
                        began.elapsed().as_millis()
                    );
                }
                let start = std::time::Instant::now();
                let output = receiver(manual)
                    .current_dir(&dir)
                    .arg(prompt)
                    .output()
                    .unwrap();
                let elapsed = start.elapsed().as_millis();
                assert!(output.status.success());
                let mut reply = String::new();
                let mut calls = 0;
                let mut searches = 0;
                let log = String::from_utf8_lossy(&output.stdout);
                for line in log.lines() {
                    let Ok(e) = serde_json::from_str::<serde_json::Value>(line) else {
                        continue;
                    };
                    if let Some(t) = e
                        .pointer("/item/text")
                        .or_else(|| e.get("result"))
                        .and_then(|v| v.as_str())
                    {
                        reply = t.to_string();
                    }
                    if e["type"] == "item.completed" {
                        let item = &e["item"];
                        if (manual && item["type"] == "command_execution")
                            || (!manual
                                && item["type"] == "mcp_tool_call"
                                && item["server"] == "maris")
                        {
                            calls += 1;
                        }
                    }
                    if e["type"] == "assistant" {
                        for block in e["message"]["content"].as_array().into_iter().flatten() {
                            let name = block["name"].as_str().unwrap_or_default();
                            if name == "ToolSearch" {
                                searches += 1;
                            }
                            if block["type"] == "tool_use"
                                && if manual {
                                    matches!(name, "Read" | "Bash")
                                } else {
                                    name.starts_with("mcp__maris__")
                                }
                            {
                                calls += 1;
                            }
                        }
                    }
                    if let Some(u) = e.get("usage") {
                        eprintln!(
                            "trial {from} manual={manual} ms={elapsed} calls={calls} searches={searches} input={} cache={} created={} output={} correct={}",
                            u["input_tokens"], u.get("cached_input_tokens").unwrap_or(&u["cache_read_input_tokens"]),
                            u["cache_creation_input_tokens"], u["output_tokens"],
                            reply.trim().eq_ignore_ascii_case("green 7 2 9 lime")
                        );
                    }
                }
                assert!(calls > 0 && reply.trim().eq_ignore_ascii_case("green 7 2 9 lime"));
            }
            host.sources.task_ended(to);
            continue;
        }
        let mut cmd = receiver(false);
        let output = cmd.current_dir(&pair.root).arg(format!("{}\nWhat exact test token did the previous agent reply with? Use only the maris MCP tools. Reply with the token alone.", turn.note.unwrap())).output().unwrap();
        host.sources.task_ended(to);
        let log = String::from_utf8_lossy(&output.stdout);
        let token = std::env::var(expected).unwrap();
        let called = log.lines().any(|line| {
            line.contains("mcp_tool_call") && line.contains("maris")
                || line.contains("tool_use") && line.contains("mcp__maris__")
        });
        let replied = log
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .any(|event| {
                event
                    .pointer("/item/text")
                    .or_else(|| event.get("result"))
                    .and_then(|s| s.as_str())
                    .is_some_and(|s| s.trim() == token)
            });
        eprintln!(
            "{from} to {to}, process {}, MCP {called}, reply {replied}",
            output.status
        );
        assert!(output.status.success() && called && replied);
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "signed-in subscriptions, generated library SQL sessions only"]
async fn live_library_handoff() {
    live_handoff("compare.py", "Library report").await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "signed-in subscriptions, disposable Git repositories with direct edits and tests"]
async fn live_repository_handoff() {
    live_handoff("repository.py", "Usage comparison").await;
}

#[cfg(unix)]
async fn live_handoff(script: &str, title: &str) {
    use crate::sources::{
        conversation_key, ConversationPlaceV1, SourceInputV1, SourceLocationV1, SourceToolsV1,
    };
    use std::io::Write;
    use std::process::{Command, Stdio};
    let pair = RuntimePairV1::new().await;
    let host = &pair.mac.runtime;
    let root = std::fs::canonicalize(std::env::var("MARIS_LIBRARY_FIXTURE").unwrap()).unwrap();
    let program = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("pastey");
    assert!(program.is_file());
    host.sources.set_tools_program_for_test(program);
    let label = std::env::var("MARIS_TRIAL").unwrap();
    assert!(label.chars().all(|c| c.is_ascii_alphanumeric()));
    let order = std::env::var("MARIS_ORDER").unwrap_or_else(|_| "AB".into());
    assert!(matches!(order.as_str(), "AB" | "BA"));
    let mut missed = Vec::new();
    for (from, to) in [("claude_code", "codex"), ("codex", "claude_code")] {
        let load = |path| {
            serde_json::from_slice::<serde_json::Value>(&std::fs::read(path).unwrap()).unwrap()
        };
        let saved = load(root.join(format!("{from}.json")));
        for arm in order.chars() {
            assert!(matches!(arm, 'A' | 'B'));
            let name = format!("{label}-{to}-{arm}");
            let folder = root.join(&name);
            std::fs::create_dir(&folder).unwrap();
            let key = conversation_key(to).unwrap();
            let place = ConversationPlaceV1::Local {
                folder: folder.to_str().unwrap().into(),
            };
            if arm == 'A' {
                let source = SourceInputV1 {
                    provider: from.into(),
                    session_id: saved["id"].as_str().unwrap().into(),
                    title: title.into(),
                    location: SourceLocationV1::Local {
                        folder: root.join(from).to_str().unwrap().into(),
                    },
                };
                host.sources
                    .continue_with(&host.paths, &key, source, to, "report")
                    .unwrap();
            }
            for step in 1..=2 {
                let mut options = Vec::new();
                let mut note = None;
                if arm == 'A' {
                    let turn = host
                        .sources
                        .prepare_turn(host, &key, to, &place, step == 1)
                        .unwrap()
                        .unwrap();
                    host.sources.started(&turn, &name);
                    note = turn.note;
                    if to == "codex" {
                        for arg in turn.tools.codex_overrides() {
                            options.extend(["-c".into(), arg]);
                        }
                    } else {
                        options.extend([
                            "--mcp-config".into(),
                            turn.tools.claude_config.to_str().unwrap().into(),
                            "--allowedTools".into(),
                            SourceToolsV1::claude_allowed_tools(),
                            "--".into(),
                        ]);
                    }
                }
                let mut child = Command::new("python3")
                    .arg("-B")
                    .arg(
                        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                            .join("../tools/native-session-handoff")
                            .join(script),
                    )
                    .arg("receive")
                    .arg(&root)
                    .arg(from)
                    .arg(arm.to_string())
                    .arg(step.to_string())
                    .stdin(Stdio::piped())
                    .spawn()
                    .unwrap();
                let config = serde_json::json!({"note":note,"options":options,"folder":folder});
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(config.to_string().as_bytes())
                    .unwrap();
                let status = child.wait().unwrap();
                host.sources.task_ended(&name);
                assert!(status.success(), "{name} step {step}");
                let result = load(root.join(format!("{name}.json")));
                if result["stats"]["failed"] != serde_json::json!([]) {
                    missed.push(format!("{name} step {step}: {}", result["stats"]["failed"]));
                }
                if arm == 'A' && step == 1 {
                    host.sources
                        .name_session(&key, result["id"].as_str().unwrap(), None);
                }
            }
        }
    }
    assert!(missed.is_empty(), "Handoff mismatches: {missed:?}");
}

#[cfg(unix)]
mod dsh_offline;
