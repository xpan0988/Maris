//! The phone answers an incoming request (D8) through the dispatcher, on a
//! real pair of Hosts: the Mac asks Windows to continue a shared thread, and
//! Windows's Companion accepts the Review. Authority (`authorize`) and the
//! link are tested elsewhere; this is what an authorised request does.

#[cfg(unix)]
use maris_companion::CommandClassV1;

use super::*;
#[cfg(unix)]
use crate::room_control::runtime_pair_tests::{install_windows_codex, RuntimePairV1};

/// The phone the test's requests come from.
const PHONE: &str = "host:phone-1";

fn authorized(
    attempt: &str,
    state_version: Option<String>,
    command: CompanionCommandV1,
) -> AuthorizedRequestV1 {
    AuthorizedRequestV1 {
        grant_id: "grant-1".into(),
        phone_host_ref: PHONE.into(),
        session_pair: "pair-1".into(),
        attempt_id: attempt.into(),
        state_version,
        class: command.class(),
        command,
    }
}

fn here(place_id: &str) -> maris_companion::PlaceRefV1 {
    maris_companion::PlaceRefV1::Here {
        place_id: place_id.into(),
    }
}

fn session_ref(place_id: &str, agent: &str, session_id: &str) -> maris_companion::SessionRefV1 {
    maris_companion::SessionRefV1 {
        place: here(place_id),
        agent: agent.into(),
        session_id: session_id.into(),
    }
}

fn code(result: Result<Value, CompanionRefusalV1>) -> &'static str {
    result
        .err()
        .map(|refusal| refusal.code)
        .unwrap_or("answered")
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_accepts_an_incoming_request_only_as_its_user_saw_it() {
    use crate::native_agent::NativeAgentTaskStateV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows_shares(&codex, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let queued = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    let windows = &pair.windows.runtime;
    // What the phone reads first: the request in Windows's attention list,
    // with the version an answer must name.
    let attention = dispatch(
        windows,
        authorized("a0", None, CompanionCommandV1::Attention),
    )
    .unwrap();
    let item = &attention["items"][0];
    assert_eq!(item["kind"], "request");
    assert_eq!(item["taskId"], queued.task_id.as_str());
    assert_eq!(item["fromHostRef"], pair.mac.host_ref().as_str());
    let seen = item["stateVersion"].as_str().unwrap().to_owned();
    let review = pending_review(windows, &queued.task_id, storage::now_ts()).unwrap();
    assert_eq!(seen, review_version(&review));
    let accept = || CompanionCommandV1::AcceptRequest {
        review_id: queued.task_id.clone(),
    };
    assert_eq!(accept().class(), CommandClassV1::Direct);

    // Taken against another state, or no state at all: refused, and the
    // Review still waits for the user.
    let deny = CompanionCommandV1::DenyRequest {
        review_id: queued.task_id.clone(),
    };
    assert_eq!(
        code(dispatch(
            windows,
            authorized("a1", Some("review:other".into()), deny)
        )),
        "companion_state_moved"
    );
    assert_eq!(
        code(dispatch(windows, authorized("a2", None, accept()))),
        "companion_state_version_required"
    );
    assert_eq!(codex.turn_starts(), 0, "nothing runs before Accept");
    assert!(pair.windows_reviews().contains(&queued.task_id));

    // As the user saw it: accepted through the desktop's own Accept path.
    let answer = dispatch(windows, authorized("a3", Some(seen.clone()), accept())).unwrap();
    assert_eq!(answer["status"]["taskId"], queued.task_id.as_str());
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    assert_eq!(codex.turn_starts(), 1);

    // Answered, it leaves the list, and the list's version moves.
    let after = dispatch(
        windows,
        authorized("a3b", None, CompanionCommandV1::Attention),
    )
    .unwrap();
    assert!(after["items"].as_array().unwrap().is_empty());
    assert_ne!(after["version"], attention["version"]);

    // Accept applies once: the Review is gone, so the same version is stale.
    assert_eq!(
        code(dispatch(windows, authorized("a4", Some(seen), accept()))),
        "companion_state_moved"
    );

    // The task's version follows its lifecycle; Stop on a finished task still
    // reaches the command, which decides.
    let status = dispatch(
        windows,
        authorized(
            "a5",
            None,
            CompanionCommandV1::TaskStatus {
                task_id: queued.task_id.clone(),
            },
        ),
    )
    .unwrap();
    assert!(status["stateVersion"]
        .as_str()
        .unwrap()
        .starts_with("task:"));
    let stale = dispatch(
        windows,
        authorized(
            "a6",
            Some("task:other".into()),
            CompanionCommandV1::Stop {
                task_id: queued.task_id.clone(),
            },
        ),
    );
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
    assert_eq!(
        see("s0", CompanionCommandV1::ListPlaces).unwrap()["places"],
        serde_json::json!([])
    );
    let unknown = see(
        "s1",
        CompanionCommandV1::ListSessions {
            place_id: Some("not-a-place".into()),
        },
    );
    assert_eq!(code(unknown), "companion_command_refused");

    // The desk chose the folder: it is a Place, by id.
    crate::places::remember(&windows.paths, codex.workspace.to_str().unwrap()).unwrap();
    let places = see("s2", CompanionCommandV1::ListPlaces).unwrap();
    let place_id = places["places"][0]["placeId"].as_str().unwrap().to_owned();
    assert_eq!(places["places"][0]["name"], "PasteySessionTest");

    let sessions = see("s3", CompanionCommandV1::ListSessions { place_id: None }).unwrap();
    let listed = sessions["sessions"].as_array().unwrap();
    let session = listed
        .iter()
        .find(|entry| entry["session"]["sessionId"] == SESSION)
        .expect("the session is listed");
    assert_eq!(session["placeId"], place_id.as_str());
    assert_eq!(session["session"]["provider"], "claude_code");

    let history = see(
        "s4",
        CompanionCommandV1::SessionHistory {
            session: session_ref(&place_id, "claude_code", SESSION),
        },
    )
    .unwrap();
    assert_eq!(history["snapshot"]["session"]["sessionId"], SESSION);
    assert!(
        !history["snapshot"]["recent"].as_array().unwrap().is_empty(),
        "what it recorded lately"
    );
    assert!(history["lineage"]["continues"]
        .as_array()
        .unwrap()
        .is_empty());
    let wrong_agent = see(
        "s5",
        CompanionCommandV1::SessionHistory {
            session: session_ref(&place_id, "shell", SESSION),
        },
    );
    assert_eq!(code(wrong_agent), "companion_command_refused");

    let devices = see("s6", CompanionCommandV1::DevicesAndPermissions).unwrap();
    let bridge = &devices["bridges"][0];
    assert_eq!(bridge["shares"][0]["readSessions"], true);
    assert_eq!(
        bridge["bridgeId"],
        crate::room_control::runtime_pair_tests::ROOM
    );
    assert!(bridge["pairedDevices"].is_array());
    let text = devices.to_string();
    for secret in ["roomCode", "addDeviceCode", "ticket", "qrSvg"] {
        assert!(!text.contains(secret), "{secret} must not reach the phone");
    }

    let configuration = see("s7", CompanionCommandV1::HostConfiguration).unwrap();
    assert_eq!(configuration["notifications"]["local"], true);
    assert!(configuration["agents"].is_array());
    assert_eq!(
        see("s8", CompanionCommandV1::ListMovements).unwrap()["movements"],
        serde_json::json!([])
    );
}

/// A local run that ended while Maris was not in front waits in the
/// attention list until opened, then leaves it on every device.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_finished_run_waits_in_attention_until_the_phone_opens_it() {
    use crate::native_agent::{NativeSessionOptionsV1, PairClaudeFixtureV1};
    use crate::runs::ProviderV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    let windows = &pair.windows.runtime;
    crate::runs::start_listener(windows);
    let _claude = PairClaudeFixtureV1::install(&mut windows.native_agents.lock(), &codex.workspace);
    let before = dispatch(
        windows,
        authorized("f0", None, CompanionCommandV1::Attention),
    )
    .unwrap();
    assert!(before["items"].as_array().unwrap().is_empty());

    let started = crate::runs::start_local_turn(
        windows,
        ProviderV1::ClaudeCode,
        &codex.workspace,
        "Do the task",
        true,
        &NativeSessionOptionsV1::default(),
        None,
    )
    .unwrap();
    let mut attention = Value::Null;
    for _ in 0..200 {
        attention = dispatch(
            windows,
            authorized("f1", None, CompanionCommandV1::Attention),
        )
        .unwrap();
        if attention["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["kind"] == "finished"))
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let item = &attention["items"][0];
    assert_eq!(item["kind"], "finished", "{attention}");
    assert_eq!(item["id"], format!("finished:{}", started.task_id));
    assert_eq!(item["agent"], "Claude");
    assert_eq!(item["place"], "PasteySessionTest");
    assert!(item["endedAt"].as_i64().is_some());
    assert!(item["stateVersion"].as_str().unwrap().starts_with("task:"));

    // Reading it again is not opening it; opening it on the phone is.
    let again = dispatch(
        windows,
        authorized("f2", None, CompanionCommandV1::Attention),
    )
    .unwrap();
    assert_eq!(again["version"], attention["version"]);
    let opened = dispatch(
        windows,
        authorized(
            "f3",
            None,
            CompanionCommandV1::TaskStatus {
                task_id: started.task_id.clone(),
            },
        ),
    );
    assert_eq!(
        opened.unwrap()["status"]["taskId"],
        started.task_id.as_str()
    );
    let after = dispatch(
        windows,
        authorized("f4", None, CompanionCommandV1::Attention),
    )
    .unwrap();
    assert!(after["items"].as_array().unwrap().is_empty(), "{after}");
    assert_ne!(after["version"], attention["version"]);
}

/// A phone keeps its user's work moving as the desk does: a new
/// conversation and its next turn in a Place, an existing session continued
/// only where it saw it end, and Sources with Continue with…; each only
/// against the state it read.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_starts_turns_and_continues_sessions_only_as_it_saw_them() {
    use crate::native_agent::{
        NativeAgentTaskStateV1, PairClaudeFixtureV1, PAIR_EXISTING_SESSION as SESSION,
    };
    use maris_companion::SessionRefV1;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    let windows = &pair.windows.runtime;
    let claude = PairClaudeFixtureV1::install(&mut windows.native_agents.lock(), &codex.workspace);
    claude.existing_session();
    {
        let mut native = windows.native_agents.lock();
        native.read_claude_sessions_at_for_test(&claude.config());
        native.ask_claude_at_for_test(&claude.cli());
    }
    crate::places::remember(&windows.paths, codex.workspace.to_str().unwrap()).unwrap();
    let call = |attempt: &str, version: Option<&str>, command| {
        dispatch(
            windows,
            authorized(attempt, version.map(str::to_owned), command),
        )
    };
    let place = |attempt: &str| {
        let places = call(attempt, None, CompanionCommandV1::ListPlaces).unwrap();
        (
            places["places"][0]["placeId"].as_str().unwrap().to_owned(),
            places["places"][0]["stateVersion"]
                .as_str()
                .unwrap()
                .to_owned(),
        )
    };
    let ends = |task_id: String| async move {
        for _ in 0..200 {
            let status = windows.native_agents.lock().task_status(&task_id).unwrap();
            if !matches!(
                status.state,
                NativeAgentTaskStateV1::Queued | NativeAgentTaskStateV1::Running
            ) {
                return status.state;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("{task_id} did not end");
    };
    let (place_id, version) = place("t0");
    let new = |text: &str, conversation_id: Option<&str>| CompanionCommandV1::NewConversation {
        place: here(&place_id),
        agent: "claude_code".into(),
        text: text.into(),
        model: None,
        effort: None,
        conversation_id: conversation_id.map(str::to_owned),
    };

    // An existing session: continued only while it ends where the phone saw it.
    let named = SessionRefV1 {
        place: here(&place_id),
        agent: "claude_code".into(),
        session_id: SESSION.into(),
    };
    let history = call(
        "t4",
        None,
        CompanionCommandV1::SessionHistory {
            session: session_ref(&place_id, "claude_code", SESSION),
        },
    )
    .unwrap();
    let session_version = history["stateVersion"].as_str().unwrap().to_owned();
    assert!(session_version.starts_with("session:"));
    // With an effort chosen, as the desk may: Claude Code's `-p --resume`.
    let go_on = || CompanionCommandV1::ContinueSession {
        session: named.clone(),
        text: "Go on".into(),
        model: None,
        effort: Some("low".into()),
    };
    assert_eq!(
        code(call("t5", Some("session:other"), go_on())),
        "companion_state_moved"
    );
    let continued = call("t6", Some(&session_version), go_on()).unwrap();
    let task_id = continued["status"]["taskId"].as_str().unwrap().to_owned();
    assert_eq!(
        ends(task_id.clone()).await,
        NativeAgentTaskStateV1::Completed,
        "{:?}",
        windows.native_agents.lock().task_status(&task_id)
    );
    assert_eq!(claude.runs().len(), 1);
    let runs = claude.runs();
    assert!(
        runs[0].contains(&format!("--resume {SESSION}")) && runs[0].contains("--effort low"),
        "the session itself: {runs:?}"
    );
    let moved = call("t6b", Some(&session_version), go_on());
    assert_eq!(
        code(moved),
        "companion_state_moved",
        "it no longer ends where the phone saw it"
    );

    // A turn names the Place as the phone read it.
    assert_eq!(
        code(call("t1", None, new("Do the task", None))),
        "companion_state_version_required"
    );
    assert_eq!(
        code(call("t2", Some("place:other"), new("Do the task", None))),
        "companion_state_moved"
    );
    assert_eq!(claude.runs().len(), 1, "nothing more ran");
    let started = call("t3", Some(&version), new("Do the task", None)).unwrap();
    let task_id = started["status"]["taskId"].as_str().unwrap().to_owned();
    assert_eq!(ends(task_id).await, NativeAgentTaskStateV1::Completed);
    assert_eq!(claude.runs().len(), 2);

    // Sources: one conversation may read the session; each change names
    // the list as the phone read it.
    let sources = call(
        "t7",
        None,
        CompanionCommandV1::ConversationSources {
            conversation_id: "phone-1".into(),
        },
    )
    .unwrap();
    assert_eq!(sources["sources"], serde_json::json!([]));
    let empty = sources["stateVersion"].as_str().unwrap().to_owned();
    let attach = || CompanionCommandV1::AttachSource {
        conversation_id: "phone-1".into(),
        source: named.clone(),
    };
    let attached = call("t8", Some(&empty), attach()).unwrap();
    assert_eq!(attached["sources"][0]["id"], "S1");
    assert_eq!(attached["sources"][0]["sessionId"], SESSION);
    assert_eq!(
        code(call("t9", Some(&empty), attach())),
        "companion_state_moved"
    );
    let detach = CompanionCommandV1::DetachSource {
        conversation_id: "phone-1".into(),
        source_id: None,
    };
    let detached = call(
        "t10",
        Some(attached["stateVersion"].as_str().unwrap()),
        detach,
    )
    .unwrap();
    assert_eq!(detached["sources"], serde_json::json!([]));

    // Continue with…: a new conversation here continues the session, and
    // its first turn is a NewConversation naming it.
    let fresh = call(
        "t11",
        None,
        CompanionCommandV1::ConversationSources {
            conversation_id: "phone-2".into(),
        },
    )
    .unwrap();
    let continue_with = CompanionCommandV1::ContinueWith {
        conversation_id: "phone-2".into(),
        agent: "claude_code".into(),
        place: here(&place_id),
        source: named.clone(),
    };
    call(
        "t12",
        Some(fresh["stateVersion"].as_str().unwrap()),
        continue_with,
    )
    .unwrap();
    let lineage = call(
        "t13",
        None,
        CompanionCommandV1::ConversationSources {
            conversation_id: "phone-2".into(),
        },
    )
    .unwrap();
    assert_eq!(
        lineage["continues"]["place"],
        "folder \u{201c}PasteySessionTest\u{201d} on this device"
    );
    let (_, version) = place("t14");
    let first = call("t15", Some(&version), new("Pick it up", Some("phone-2"))).unwrap();
    ends(first["status"]["taskId"].as_str().unwrap().to_owned()).await;
    assert_eq!(claude.runs().len(), 3);
}

/// A movement from the phone: the Mac's Companion proposes sending a Place
/// to Windows, then approves exactly the movement it was shown. The desk's
/// commands reach Windows over the Bridge, so each call runs on a blocking
/// thread, as on the link.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_moves_a_place_only_as_it_saw_it() {
    phone_movement(false, false).await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_moves_a_place_with_a_claude_source() {
    phone_movement(true, false).await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_decides_a_handoff_request_and_receives_the_result() {
    phone_movement(false, true).await;
}

#[cfg(unix)]
async fn phone_movement(with_source: bool, answer: bool) {
    use crate::room_control::runtime_pair_tests::ROOM;
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(&codex.program);
    let mac = pair.mac.runtime.clone();
    let folder = pair.root.join("mac-places").join("app");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("README.md"), "hello").unwrap();
    crate::places::remember(&mac.paths, folder.to_str().unwrap()).unwrap();
    let call = |attempt: &'static str, version: Option<String>, command: CompanionCommandV1| {
        let mac = mac.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                dispatch(&mac, authorized(attempt, version, command))
            })
            .await
            .unwrap()
        }
    };
    let places = call("m0", None, CompanionCommandV1::ListPlaces)
        .await
        .unwrap();
    let place_id = places["places"][0]["placeId"].as_str().unwrap().to_owned();
    let place_version = places["places"][0]["stateVersion"]
        .as_str()
        .unwrap()
        .to_owned();
    let _fixture = if with_source {
        let claude = crate::native_agent::PairClaudeFixtureV1::install(
            &mut mac.native_agents.lock(),
            &folder,
        );
        claude.existing_session();
        mac.native_agents
            .lock()
            .read_claude_sessions_at_for_test(&claude.config());
        mac.native_agents
            .lock()
            .ask_claude_at_for_test(&claude.cli());
        let conversation_id = "handoff-source".to_string();
        let empty = call(
            "empty",
            None,
            CompanionCommandV1::ConversationSources {
                conversation_id: conversation_id.clone(),
            },
        )
        .await
        .unwrap();
        let source = session_ref(
            &place_id,
            "claude_code",
            crate::native_agent::PAIR_EXISTING_SESSION,
        );
        let attached = call(
            "attach",
            Some(empty["stateVersion"].as_str().unwrap().into()),
            CompanionCommandV1::AttachSource {
                conversation_id,
                source,
            },
        )
        .await
        .unwrap();
        assert_eq!(
            attached["sources"][0]["sessionId"],
            crate::native_agent::PAIR_EXISTING_SESSION
        );
        Some(claude)
    } else {
        None
    };
    let propose = || CompanionCommandV1::ProposeMovement {
        place_id: place_id.clone(),
        bridge_id: ROOM.into(),
        target_host_ref: pair.windows.host_ref().as_str().into(),
        task: "Fix the README".into(),
        conversation_id: with_source.then(|| "handoff-source".into()),
    };
    assert_eq!(propose().class(), CommandClassV1::Direct);
    assert_eq!(
        code(call("m1", Some("place:other".into()), propose()).await),
        "companion_state_moved"
    );
    let proposed = call("m2", Some(place_version), propose()).await.unwrap();
    assert_eq!(
        proposed["movement"]["sourceWorkspaceName"], "app",
        "{proposed}"
    );
    let movement_id = proposed["movement"]["movementId"]
        .as_str()
        .unwrap()
        .to_owned();
    let shown = proposed["stateVersion"].as_str().unwrap().to_owned();
    let approve = || CompanionCommandV1::ApproveMovement {
        bridge_id: ROOM.into(),
        movement_id: movement_id.clone(),
    };
    assert_eq!(
        code(call("m3", Some("movement:other".into()), approve()).await),
        "companion_state_moved"
    );
    let approved = call("m4", Some(shown.clone()), approve()).await;
    let approved = approved.expect("approved");
    assert_eq!(proposed["movement"]["state"], "awaiting_approval");
    assert_eq!(approved["movement"]["state"], "agent_running", "{approved}");
    // Applied once: the movement moved on, so the same version is stale.
    assert_eq!(
        code(call("m5", Some(shown), approve()).await),
        "companion_state_moved"
    );
    // Codex runs there only after Windows's own user accepts.
    let task_id = approved["movement"]["taskId"].as_str().unwrap().to_owned();
    pair.windows_review_appears(&task_id).await;
    assert_eq!(codex.turn_starts(), 0);

    if answer {
        codex.asks_approval();
        pair.windows_accepts(&task_id).unwrap();
        for _ in 0..200 {
            let needs = call("review", None, CompanionCommandV1::Attention)
                .await
                .unwrap();
            if let Some(item) = needs["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["kind"] == "approval")
            {
                assert_eq!(item["taskId"], task_id);
                let status = call(
                    "status",
                    None,
                    CompanionCommandV1::TaskStatus {
                        task_id: task_id.clone(),
                    },
                )
                .await
                .unwrap();
                let review = &status["status"]["nativeDecisions"][0];
                assert_eq!(review["canAccept"], true, "{review}");
                let decision = CompanionCommandV1::DecideNative {
                    task_id: task_id.clone(),
                    review_ref: review["reviewRef"].as_str().unwrap().into(),
                    content_digest: review["contentDigest"].as_str().unwrap().into(),
                    decision: maris_companion::NativeDecisionV1::ApproveOnce,
                };
                call(
                    "answer",
                    Some(item["stateVersion"].as_str().unwrap().into()),
                    decision,
                )
                .await
                .unwrap();
                assert_eq!(
                    pair.mac_task_ends(&task_id).await.state,
                    crate::native_agent::NativeAgentTaskStateV1::Completed
                );
                for _ in 0..200 {
                    let status = mac
                        .native_agents
                        .lock()
                        .movement_status(&movement_id)
                        .unwrap();
                    if status.state
                        == crate::native_agent::NativeAgentWorkspaceMovementStateV1::Completed
                    {
                        let receipt = call(
                            "receipt",
                            None,
                            CompanionCommandV1::TaskStatus {
                                task_id: task_id.clone(),
                            },
                        )
                        .await
                        .unwrap();
                        assert_eq!(receipt["handoff"]["appliedHere"], true);
                        assert_eq!(receipt["handoff"]["state"], "completed");
                        assert!(
                            !pair
                                .windows
                                .runtime
                                .native_agents
                                .lock()
                                .task_handoff(&task_id)
                                .unwrap()
                                .1
                        );
                        assert_eq!(codex.approval_answers().len(), 1);
                        assert_eq!(codex.turn_starts(), 1);
                        return;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                panic!(
                    "return pending: {:?} {:?}",
                    mac.native_agents.lock().movement_status(&movement_id),
                    pair.windows
                        .runtime
                        .native_agents
                        .lock()
                        .movement_status(&movement_id)
                );
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("missing handoff approval");
    }

    // Nothing needs resolving yet. Then the Mac loses track of the task, as
    // when a delivery to Windows fails: it is on the Bridge's recovery
    // card. Reconcile asks Windows about exactly that task; Retry applies
    // only to a movement the card shows, and only as the phone read the card.
    assert_eq!(
        call("m5b", None, CompanionCommandV1::ListMovements)
            .await
            .unwrap()["movements"],
        serde_json::json!([])
    );
    mac.native_agents
        .lock()
        .fail_remote_delivery(&task_id)
        .unwrap();
    let mut movements = Value::Null;
    // Up to 20 s: under a full test run the Bridge takes its time.
    for _ in 0..400 {
        movements = call("m6", None, CompanionCommandV1::ListMovements)
            .await
            .unwrap();
        if movements["movements"][0]["projection"]["movement"]["state"] == "interrupted" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let card = &movements["movements"][0];
    assert_eq!(
        card["projection"]["movement"]["code"], "native_agent_reconciliation_required",
        "{movements}"
    );
    assert_eq!(card["bridgeId"], ROOM);
    assert_eq!(
        card["projection"]["task"]["taskId"],
        task_id.as_str(),
        "{movements}"
    );
    let recovery = card["stateVersion"].as_str().unwrap().to_owned();
    let reconcile = |task_id: &str| CompanionCommandV1::Reconcile {
        bridge_id: ROOM.into(),
        task_id: task_id.into(),
    };
    assert_eq!(
        code(call("m7", Some("recovery:other".into()), reconcile(&task_id)).await),
        "companion_state_moved"
    );
    assert_eq!(
        code(
            call(
                "m8",
                Some(recovery.clone()),
                reconcile("native-agent:other")
            )
            .await
        ),
        "companion_state_moved"
    );
    let asked = call("m9", Some(recovery.clone()), reconcile(&task_id))
        .await
        .unwrap();
    assert!(asked["asked"].is_object(), "{asked}");
    let retry = |movement_id: &str| CompanionCommandV1::RetryReturn {
        bridge_id: ROOM.into(),
        movement_id: movement_id.into(),
    };
    assert_eq!(
        code(
            call(
                "m10",
                Some(recovery.clone()),
                retry("native-agent-movement:other")
            )
            .await
        ),
        "companion_state_moved"
    );
    // Nothing to deliver yet: the desk's own command refuses.
    assert_eq!(
        code(call("m11", Some(recovery), retry(&movement_id)).await),
        "companion_command_refused"
    );
    let unknown = CompanionCommandV1::Reconcile {
        bridge_id: "no-such-bridge".into(),
        task_id: task_id.clone(),
    };
    assert_eq!(
        code(call("m12", Some("recovery:x".into()), unknown).await),
        "companion_command_refused"
    );
}

/// Work on another device from the phone: the Mac's Companion reads what
/// Windows shares with the Mac and the sessions there, starts a Claude Code
/// conversation in that shared folder and continues an existing session
/// there, each only as it read it and each only after Windows's own Accept;
/// and attaches that session as a Source and continues it on Windows.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_works_in_a_folder_another_device_shares() {
    use crate::native_agent::{
        NativeAgentTaskStateV1, PairClaudeFixtureV1, PAIR_EXISTING_SESSION as SESSION,
    };
    use crate::room_control::runtime_pair_tests::ROOM;
    use maris_companion::{PlaceRefV1, SessionRefV1};
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    let windows = pair.windows.runtime.clone();
    let claude = PairClaudeFixtureV1::install(&mut windows.native_agents.lock(), &codex.workspace);
    claude.existing_session();
    {
        let mut native = windows.native_agents.lock();
        native.use_codex_for_test(&codex.program);
        native.read_claude_sessions_at_for_test(&claude.config());
        native.ask_claude_at_for_test(&claude.cli());
    }
    pair.windows_shares(&codex, true, true).await;
    let mac = pair.mac.runtime.clone();
    crate::runs::start_listener(&mac);
    let windows_host = pair.windows.host_ref().as_str().to_owned();
    let call = |attempt: &'static str, version: Option<String>, command: CompanionCommandV1| {
        let mac = mac.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                dispatch(&mac, authorized(attempt, version, command))
            })
            .await
            .unwrap()
        }
    };

    // What Windows shares with the Mac, and its sessions there.
    let shared = call(
        "w0",
        None,
        CompanionCommandV1::SharedWith {
            bridge_id: ROOM.into(),
            host_ref: windows_host.clone(),
        },
    )
    .await
    .unwrap();
    let scope = &shared["scopes"][0];
    assert_eq!(scope["scope"]["label"], "PasteySessionTest", "{shared}");
    let scope_ref = scope["scope"]["scopeRef"].as_str().unwrap().to_owned();
    let place_version = scope["stateVersion"].as_str().unwrap().to_owned();
    assert!(place_version.starts_with("shared_place:"));
    assert!(
        shared["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["session"]["sessionId"] == SESSION),
        "{shared}"
    );
    let place = PlaceRefV1::Shared {
        bridge_id: ROOM.into(),
        host_ref: windows_host.clone(),
        scope_ref: scope_ref.clone(),
    };

    // A new conversation there, as the phone read the share.
    let new = |text: &str| CompanionCommandV1::NewConversation {
        place: place.clone(),
        agent: "claude_code".into(),
        text: text.into(),
        model: None,
        effort: None,
        conversation_id: None,
    };
    assert_eq!(
        code(call("w1", Some("shared_place:other".into()), new("Do the task")).await),
        "companion_state_moved"
    );
    let queued = call("w2", Some(place_version), new("Do the task"))
        .await
        .unwrap();
    let task_id = queued["status"]["taskId"].as_str().unwrap().to_owned();
    assert_eq!(
        queued["status"]["state"], "queued",
        "Windows's user decides: {queued}"
    );
    pair.windows_review_appears(&task_id).await;
    assert!(claude.runs().is_empty(), "nothing runs before Accept");
    // The phone sees it as work this Host asked Windows for.
    let listed = call(
        "w2b",
        None,
        CompanionCommandV1::ListSessions { place_id: None },
    )
    .await
    .unwrap();
    let remote = &listed["remoteRuns"][0];
    assert_eq!(remote["taskId"], task_id.as_str(), "{listed}");
    assert_eq!(
        (remote["bridgeId"].as_str(), remote["hostRef"].as_str()),
        (Some(ROOM), Some(windows_host.as_str()))
    );
    pair.windows_accepts(&task_id).unwrap();
    assert_eq!(
        pair.mac_task_ends(&task_id).await.state,
        NativeAgentTaskStateV1::Completed
    );
    assert_eq!(claude.runs().len(), 1);
    // Its end waits in the Mac's attention list, naming Windows, until the
    // phone opens it.
    let mut attention = Value::Null;
    for _ in 0..100 {
        attention = call("w2c", None, CompanionCommandV1::Attention)
            .await
            .unwrap();
        if attention["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let item = &attention["items"][0];
    assert_eq!(item["kind"], "finished", "{attention}");
    assert_eq!(item["taskId"], task_id.as_str());
    assert_eq!(item["onHostRef"], windows_host.as_str());
    assert_eq!(item["agent"], "Claude");
    call(
        "w2d",
        None,
        CompanionCommandV1::TaskStatus {
            task_id: task_id.clone(),
        },
    )
    .await
    .unwrap();
    let opened = call("w2e", None, CompanionCommandV1::Attention)
        .await
        .unwrap();
    assert!(opened["items"].as_array().unwrap().is_empty(), "{opened}");

    // The existing session there, continued only where the phone saw it end.
    let named = SessionRefV1 {
        place: place.clone(),
        agent: "claude_code".into(),
        session_id: SESSION.into(),
    };
    let history = call(
        "w3",
        None,
        CompanionCommandV1::SessionHistory {
            session: named.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        history["snapshot"]["session"]["sessionId"], SESSION,
        "{history}"
    );
    let session_version = history["stateVersion"].as_str().unwrap().to_owned();
    let go_on = || CompanionCommandV1::ContinueSession {
        session: named.clone(),
        text: "What word?".into(),
        model: None,
        effort: Some("low".into()),
    };
    assert_eq!(
        code(call("w4", Some("shared_session:other".into()), go_on()).await),
        "companion_state_moved"
    );
    let queued = call("w5", Some(session_version.clone()), go_on())
        .await
        .unwrap();
    let task_id = queued["status"]["taskId"].as_str().unwrap().to_owned();
    pair.windows_review_appears(&task_id).await;
    pair.windows_accepts(&task_id).unwrap();
    assert_eq!(
        pair.mac_task_ends(&task_id).await.state,
        NativeAgentTaskStateV1::Completed
    );
    let runs = claude.runs();
    assert!(
        runs[1].contains(&format!("--resume {SESSION}")) && runs[1].contains("--effort low"),
        "{runs:?}"
    );
    assert_eq!(
        code(call("w6", Some(session_version), go_on()).await),
        "companion_state_moved",
        "it moved on"
    );

    // That session as a Source, and Continue with… on Windows.
    let sources = call(
        "w7",
        None,
        CompanionCommandV1::ConversationSources {
            conversation_id: "phone-remote".into(),
        },
    )
    .await
    .unwrap();
    let attach = CompanionCommandV1::AttachSource {
        conversation_id: "phone-remote".into(),
        source: named.clone(),
    };
    let attached = call(
        "w8",
        Some(sources["stateVersion"].as_str().unwrap().to_owned()),
        attach,
    )
    .await
    .unwrap();
    assert_eq!(
        attached["sources"][0]["location"]["kind"], "remote",
        "{attached}"
    );
    assert_eq!(
        attached["sources"][0]["location"]["scopeRef"],
        scope_ref.as_str()
    );
    let fresh = call(
        "w9",
        None,
        CompanionCommandV1::ConversationSources {
            conversation_id: "phone-there".into(),
        },
    )
    .await
    .unwrap();
    let continue_with = CompanionCommandV1::ContinueWith {
        conversation_id: "phone-there".into(),
        agent: "claude_code".into(),
        place: place.clone(),
        source: named.clone(),
    };
    call(
        "w10",
        Some(fresh["stateVersion"].as_str().unwrap().to_owned()),
        continue_with,
    )
    .await
    .unwrap();
    let lineage = call(
        "w11",
        None,
        CompanionCommandV1::ConversationSources {
            conversation_id: "phone-there".into(),
        },
    )
    .await
    .unwrap();
    let label = lineage["continues"]["place"].as_str().unwrap();
    assert!(
        label.starts_with("folder \u{201c}PasteySessionTest\u{201d} on ")
            && !label.ends_with("this device"),
        "{label}"
    );

    // Stop for work on Windows reaches Windows, as the desk's Stop does.
    let shared = call(
        "w12",
        None,
        CompanionCommandV1::SharedWith {
            bridge_id: ROOM.into(),
            host_ref: windows_host.clone(),
        },
    )
    .await
    .unwrap();
    let version = shared["scopes"][0]["stateVersion"]
        .as_str()
        .unwrap()
        .to_owned();
    let queued = call("w13", Some(version), new("Never mind")).await.unwrap();
    let task_id = queued["status"]["taskId"].as_str().unwrap().to_owned();
    pair.windows_review_appears(&task_id).await;
    let listed = call(
        "w14",
        None,
        CompanionCommandV1::ListSessions { place_id: None },
    )
    .await
    .unwrap();
    let running = listed["remoteRuns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|run| run["taskId"] == task_id.as_str())
        .unwrap()
        .clone();
    let stop = || CompanionCommandV1::Stop {
        task_id: task_id.clone(),
    };
    assert_eq!(
        code(call("w15", Some("task:other".into()), stop()).await),
        "companion_state_moved"
    );
    let stopped = call(
        "w16",
        Some(running["stateVersion"].as_str().unwrap().to_owned()),
        stop(),
    )
    .await
    .unwrap();
    assert_eq!(stopped["status"]["state"], "cancelled", "{stopped}");
    assert_ne!(
        stopped["status"]["code"], "native_agent_cancel_delivery_uncertain",
        "{stopped}"
    );
    for _ in 0..100 {
        if !pair.windows_reviews().contains(&task_id) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(
        !pair.windows_reviews().contains(&task_id),
        "Windows no longer asks its user"
    );
    assert_eq!(claude.runs().len(), 2, "it never ran");
}

/// A command's own refusal reaches the phone as itself.
#[test]
fn an_unknown_task_is_refused_plainly() {
    let root =
        std::env::temp_dir().join(format!("maris_companion_dispatch_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    let host = crate::room_control::runtime_pair_tests::bare_host(&root, "host");
    let result = dispatch(
        &host,
        authorized(
            "a2",
            Some("task:x".into()),
            CompanionCommandV1::Stop {
                task_id: "missing".into(),
            },
        ),
    );
    assert_eq!(
        code(result),
        "companion_command_refused",
        "an unknown task is the command's own refusal"
    );
}

/// When Codex on Windows, in a run the Mac asked for, waits for approval,
/// the Mac's phone sees it in Attention and answers it as the Mac's user:
/// only as it read the run, and Windows gives the answer to Codex.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_answers_an_approval_of_a_run_on_another_device() {
    use crate::native_agent::NativeAgentTaskStateV1;
    use crate::room_control::runtime_pair_tests::ROOM;
    use maris_companion::{NativeDecisionV1 as CompanionDecisionV1, PlaceRefV1};
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(&codex.program);
    pair.windows_shares(&codex, true, true).await;
    codex.asks_approval();
    let mac = pair.mac.runtime.clone();
    let windows_host = pair.windows.host_ref().as_str().to_owned();
    let call = |attempt: &'static str, version: Option<String>, command: CompanionCommandV1| {
        let mac = mac.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                dispatch(&mac, authorized(attempt, version, command))
            })
            .await
            .unwrap()
        }
    };

    let shared = call(
        "d0",
        None,
        CompanionCommandV1::SharedWith {
            bridge_id: ROOM.into(),
            host_ref: windows_host.clone(),
        },
    )
    .await
    .unwrap();
    let scope = &shared["scopes"][0];
    let place = PlaceRefV1::Shared {
        bridge_id: ROOM.into(),
        host_ref: windows_host.clone(),
        scope_ref: scope["scope"]["scopeRef"].as_str().unwrap().to_owned(),
    };
    let queued = call(
        "d1",
        Some(scope["stateVersion"].as_str().unwrap().to_owned()),
        CompanionCommandV1::NewConversation {
            place,
            agent: "codex".into(),
            text: "Build it".into(),
            model: None,
            effort: None,
            conversation_id: None,
        },
    )
    .await
    .unwrap();
    let task_id = queued["status"]["taskId"].as_str().unwrap().to_owned();
    pair.windows_review_appears(&task_id).await;
    pair.windows_accepts(&task_id).unwrap();

    // Codex there waits; the Mac's attention list says so, naming Windows.
    let mut item = Value::Null;
    for _ in 0..200 {
        let attention = call("d2", None, CompanionCommandV1::Attention)
            .await
            .unwrap();
        if let Some(found) = attention["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == "approval")
        {
            item = found.clone();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    if item.is_null() {
        let mac_status = mac.native_agents.lock().task_status(&task_id);
        let windows_status = pair
            .windows
            .runtime
            .native_agents
            .lock()
            .task_status(&task_id);
        panic!(
            "no approval: starts {:?}\nmac {mac_status:?}\nwindows {windows_status:?}",
            codex.turn_start_lines()
        );
    }
    assert_eq!(item["taskId"], task_id.as_str(), "{item}");
    assert_eq!(item["onHostRef"], windows_host.as_str());
    assert_eq!(item["agent"], "GPT");
    let status = call(
        "d3",
        None,
        CompanionCommandV1::TaskStatus {
            task_id: task_id.clone(),
        },
    )
    .await
    .unwrap();
    let review = &status["status"]["nativeDecisions"][0];
    let decide = || CompanionCommandV1::DecideNative {
        task_id: task_id.clone(),
        review_ref: review["reviewRef"].as_str().unwrap().to_owned(),
        content_digest: review["contentDigest"].as_str().unwrap().to_owned(),
        decision: CompanionDecisionV1::ApproveOnce,
    };
    assert_eq!(
        code(call("d4", Some("task:other".into()), decide()).await),
        "companion_state_moved"
    );
    assert!(codex.approval_answers().is_empty(), "nothing reached Codex");
    call(
        "d5",
        Some(item["stateVersion"].as_str().unwrap().to_owned()),
        decide(),
    )
    .await
    .unwrap();

    // Windows gives Codex the answer, once, and the run finishes.
    assert_eq!(
        pair.mac_task_ends(&task_id).await.state,
        NativeAgentTaskStateV1::Completed
    );
    let answers = codex.approval_answers();
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert!(answers[0].contains("accept"), "{answers:?}");
    let attention = call("d6", None, CompanionCommandV1::Attention)
        .await
        .unwrap();
    assert!(
        !attention["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["kind"] == "approval"),
        "{attention}"
    );
}

/// A run Windows accepted for the Mac is listed on Windows's phone as asked
/// for by the Mac. Its approval is the Mac's to answer, so Windows's
/// attention list leaves it out; Windows's user can still Stop it.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_phone_sees_and_stops_a_run_another_device_asked_for() {
    use crate::native_agent::{NativeAgentTaskStateV1, NativeDecisionStateV1};
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(&codex.program);
    pair.windows_shares(&codex, true, true).await;
    codex.asks_approval();
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let queued = pair.mac_continues(&scope).await.unwrap();
    pair.windows_review_appears(&queued.task_id).await;
    let windows = &pair.windows.runtime;
    let item = dispatch(
        windows,
        authorized("h0", None, CompanionCommandV1::Attention),
    )
    .unwrap()["items"][0]
        .clone();
    dispatch(
        windows,
        authorized(
            "h1",
            Some(item["stateVersion"].as_str().unwrap().to_owned()),
            CompanionCommandV1::AcceptRequest {
                review_id: queued.task_id.clone(),
            },
        ),
    )
    .unwrap();

    // Codex waits for the Mac's answer.
    let waits = || {
        windows
            .native_agents
            .lock()
            .task_status(&queued.task_id)
            .is_ok_and(|status| {
                status
                    .native_decisions
                    .iter()
                    .any(|decision| decision.state == NativeDecisionStateV1::Pending)
            })
    };
    for _ in 0..200 {
        if waits() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(waits(), "Codex asks: {:?}", codex.turn_start_lines());

    // Listed as the Mac's, with the version Stop names; not in Attention.
    let sessions = dispatch(
        windows,
        authorized(
            "h2",
            None,
            CompanionCommandV1::ListSessions { place_id: None },
        ),
    )
    .unwrap();
    let hosted = sessions["hostedRuns"].as_array().unwrap();
    assert_eq!(hosted.len(), 1, "{sessions}");
    assert_eq!(hosted[0]["taskId"], queued.task_id.as_str());
    assert_eq!(hosted[0]["hostRef"], pair.mac.host_ref().as_str());
    let name = hosted[0]["deviceName"].as_str().unwrap();
    assert!(
        !["another device", "Bridge device"].contains(&name),
        "named as the desk names it: {sessions}"
    );
    assert_eq!(hosted[0]["state"], "running");
    assert!(
        sessions["runs"].as_array().unwrap().is_empty(),
        "not a run started here"
    );
    assert!(sessions["remoteRuns"].as_array().unwrap().is_empty());
    let attention = dispatch(
        windows,
        authorized("h3", None, CompanionCommandV1::Attention),
    )
    .unwrap();
    assert!(
        attention["items"].as_array().unwrap().is_empty(),
        "{attention}"
    );

    // Windows's user stops it, as the phone read it.
    let version = hosted[0]["stateVersion"].as_str().unwrap().to_owned();
    let stopped = dispatch(
        windows,
        authorized(
            "h4",
            Some(version),
            CompanionCommandV1::Stop {
                task_id: queued.task_id.clone(),
            },
        ),
    )
    .unwrap();
    assert_ne!(stopped["status"]["state"], "running", "{stopped}");
    assert!(codex.approval_answers().is_empty(), "nothing approved it");
    let ended = pair.mac_task_ends(&queued.task_id).await;
    assert_ne!(ended.state, NativeAgentTaskStateV1::Completed, "{ended:?}");
    let after = dispatch(
        windows,
        authorized(
            "h5",
            None,
            CompanionCommandV1::ListSessions { place_id: None },
        ),
    )
    .unwrap();
    assert!(
        after["hostedRuns"].as_array().unwrap().is_empty(),
        "{after}"
    );
}
