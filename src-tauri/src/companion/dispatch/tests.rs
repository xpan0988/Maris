//! The phone answers an incoming request (D8) through the dispatcher, on a
//! real pair of Hosts: the Mac asks Windows to continue a shared thread, and
//! Windows's Companion accepts the Review. Authority (`authorize`) and the
//! link are tested elsewhere; this is what an authorised request does.

use maris_companion::CommandClassV1;

use super::*;
use crate::room_control::runtime_pair_tests::{install_windows_codex, RuntimePairV1};

fn authorized(attempt: &str, state_version: Option<String>, command: CompanionCommandV1) -> AuthorizedRequestV1 {
    AuthorizedRequestV1 {
        grant_id: "grant-1".into(),
        attempt_id: attempt.into(),
        state_version,
        class: command.class(),
        command,
    }
}

fn code(result: Result<Value, CompanionRefusalV1>) -> &'static str {
    result.err().map(|refusal| refusal.code).unwrap_or("answered")
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_accepts_an_incoming_request_only_as_its_user_saw_it() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0].scope_ref.clone();
    let queued = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    let windows = &pair.windows.runtime;
    // What the phone reads first: the request in Windows's attention list,
    // with the version an answer must name.
    let attention = dispatch(windows, authorized("a0", None, CompanionCommandV1::Attention)).unwrap();
    let item = &attention["items"][0];
    assert_eq!(item["kind"], "request");
    assert_eq!(item["taskId"], queued.task_id.as_str());
    assert_eq!(item["fromHostRef"], pair.mac.host_ref().as_str());
    let seen = item["stateVersion"].as_str().unwrap().to_owned();
    let review = pending_review(windows, &queued.task_id, storage::now_ts()).unwrap();
    assert_eq!(seen, review_version(&review));
    let accept = || CompanionCommandV1::AcceptRequest { review_id: queued.task_id.clone() };
    assert_eq!(accept().class(), CommandClassV1::Direct);

    // Taken against another state, or no state at all: refused, and the
    // Review still waits for the user.
    let deny = CompanionCommandV1::DenyRequest { review_id: queued.task_id.clone() };
    assert_eq!(code(dispatch(windows, authorized("a1", Some("review:other".into()), deny))), "companion_state_moved");
    assert_eq!(code(dispatch(windows, authorized("a2", None, accept()))), "companion_state_version_required");
    assert_eq!(codex.turn_starts(), 0, "nothing runs before Accept");
    assert!(pair.windows_reviews().contains(&queued.task_id));

    // As the user saw it: accepted through the desktop's own Accept path.
    let answer = dispatch(windows, authorized("a3", Some(seen.clone()), accept())).unwrap();
    assert_eq!(answer["status"]["taskId"], queued.task_id.as_str());
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    assert_eq!(codex.turn_starts(), 1);

    // Answered, it leaves the list, and the list's version moves.
    let after = dispatch(windows, authorized("a3b", None, CompanionCommandV1::Attention)).unwrap();
    assert!(after["items"].as_array().unwrap().is_empty());
    assert_ne!(after["version"], attention["version"]);

    // Accept applies once: the Review is gone, so the same version is stale.
    assert_eq!(code(dispatch(windows, authorized("a4", Some(seen), accept()))), "companion_state_moved");

    // The task's version follows its lifecycle; Stop on a finished task still
    // reaches the command, which decides.
    let status = dispatch(windows, authorized("a5", None, CompanionCommandV1::TaskStatus { task_id: queued.task_id.clone() })).unwrap();
    assert!(status["stateVersion"].as_str().unwrap().starts_with("task:"));
    let stale = dispatch(windows, authorized("a6", Some("task:other".into()), CompanionCommandV1::Stop { task_id: queued.task_id.clone() }));
    assert_eq!(code(stale), "companion_state_moved");
}

/// Everything the phone reads names no path it could send back, and no
/// pairing secret.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_sees_what_the_desk_shows() {
    use crate::native_agent::{PairClaudeFixtureV1, PAIR_EXISTING_SESSION as SESSION};
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    let windows = &pair.windows.runtime;
    // Discovery reads only the fixtures, never this machine's Agents: an
    // existing Claude Code session in the shared folder.
    let claude = PairClaudeFixtureV1::install(&mut windows.native_agents.lock(), &codex.workspace);
    claude.existing_session();
    {
        let mut native = windows.native_agents.lock();
        native.use_codex_for_test(&codex.program);
        native.read_claude_sessions_at_for_test(&claude.config());
    }
    pair.windows_shares(&codex, true, true).await;
    let see = |attempt: &str, command| dispatch(windows, authorized(attempt, None, command));

    // No Place yet: nothing to list, and no folder can be named.
    assert_eq!(see("s0", CompanionCommandV1::ListPlaces).unwrap()["places"], serde_json::json!([]));
    let unknown = see("s1", CompanionCommandV1::ListSessions { place_id: Some("not-a-place".into()) });
    assert_eq!(code(unknown), "companion_command_refused");

    // The desk chose the folder: it is a Place, by id.
    crate::places::remember(&windows.paths, codex.workspace.to_str().unwrap()).unwrap();
    let places = see("s2", CompanionCommandV1::ListPlaces).unwrap();
    let place_id = places["places"][0]["placeId"].as_str().unwrap().to_owned();
    assert_eq!(places["places"][0]["name"], "PasteySessionTest");

    let sessions = see("s3", CompanionCommandV1::ListSessions { place_id: None }).unwrap();
    let listed = sessions["sessions"].as_array().unwrap();
    let session = listed.iter().find(|entry| entry["session"]["sessionId"] == SESSION).expect("the session is listed");
    assert_eq!(session["placeId"], place_id.as_str());
    assert_eq!(session["session"]["provider"], "claude_code");

    let history = see(
        "s4",
        CompanionCommandV1::SessionHistory { place_id: place_id.clone(), agent: "claude_code".into(), session_id: SESSION.into() },
    )
    .unwrap();
    assert_eq!(history["snapshot"]["session"]["sessionId"], SESSION);
    assert!(!history["snapshot"]["recent"].as_array().unwrap().is_empty(), "what it recorded lately");
    assert!(history["lineage"]["continues"].as_array().unwrap().is_empty());
    let wrong_agent = see(
        "s5",
        CompanionCommandV1::SessionHistory { place_id: place_id.clone(), agent: "shell".into(), session_id: SESSION.into() },
    );
    assert_eq!(code(wrong_agent), "companion_command_refused");

    let devices = see("s6", CompanionCommandV1::DevicesAndPermissions).unwrap();
    let bridge = &devices["bridges"][0];
    assert_eq!(bridge["shares"][0]["readSessions"], true);
    assert_eq!(bridge["bridgeId"], crate::room_control::runtime_pair_tests::ROOM);
    assert!(bridge["pairedDevices"].is_array());
    let text = devices.to_string();
    for secret in ["roomCode", "addDeviceCode", "ticket", "qrSvg"] {
        assert!(!text.contains(secret), "{secret} must not reach the phone");
    }

    let configuration = see("s7", CompanionCommandV1::HostConfiguration).unwrap();
    assert_eq!(configuration["notifications"]["local"], true);
    assert!(configuration["agents"].is_array());
    assert_eq!(see("s8", CompanionCommandV1::ListMovements).unwrap()["movements"], serde_json::json!([]));
}

#[test]
fn commands_not_wired_are_refused_plainly() {
    let root = std::env::temp_dir().join(format!("maris_companion_dispatch_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    let host = crate::room_control::runtime_pair_tests::bare_host(&root, "host");
    let result = dispatch(&host, authorized("a1", None, CompanionCommandV1::ListShared));
    assert_eq!(code(result), "companion_not_available");
    let result = dispatch(&host, authorized("a2", Some("task:x".into()), CompanionCommandV1::Stop { task_id: "missing".into() }));
    assert_eq!(code(result), "companion_command_refused", "an unknown task is the command's own refusal");
}
