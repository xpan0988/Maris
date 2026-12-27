//! Run only through scripts/test-dsh-offline.py. Native runtimes, isolated
//! homes and scripted model responses. No provider receives a prompt.
use super::*;
use crate::native_agent::{sessions, NativeAgentTaskStateV1 as State, NativeSessionOptionsV1};
use crate::runs::{start_local_turn, ProviderV1::*};
use crate::sources::{conversation_key, SourceInputV1, SourceLocationV1};
use std::{fs, time::Duration};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires the isolated offline DSH, Claude Code and Codex test runner"]
async fn offline_native_handoff() {
    let env = |name| std::env::var(name).unwrap();
    assert_eq!(env("MARIS_OFFLINE_TEST"), "isolated");
    let pair = RuntimePairV1::new().await;
    let host = &pair.mac.runtime;
    crate::runs::start_listener(host);
    let folder = PathBuf::from(env("MARIS_TEST_FOLDER"))
        .canonicalize()
        .unwrap();
    let program = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("pastey");
    assert!(program.is_file());
    host.sources.set_tools_program_for_test(program.clone());
    host.native_agents
        .lock()
        .add_installed_claude_code_conversation_for_test(&program);
    host.native_agents.lock().add_dsh_for_test();
    host.native_agents
        .lock()
        .use_codex_for_test(Path::new(&env("MARIS_TEST_CODEX")));
    let (claude, codex) = host.native_agents.lock().session_sources();
    let catalogs = crate::native_agent::model_catalog::read(&claude, &codex, Some("dsh"), true);
    let model = catalogs[0]
        .models
        .iter()
        .find(|m| m.is_default)
        .expect("native ACP default");
    let options = NativeSessionOptionsV1 {
        model: Some(model.id.clone()),
        effort: model.default_effort.clone(),
    };
    let sid = |task: &str| {
        host.native_agents
            .lock()
            .local_task_native_session(task)
            .unwrap()
            .session_id
    };
    let read = |provider: &str, id: &str| {
        sessions::source_history(&claude, &codex, std::slice::from_ref(&folder), provider, id)
            .unwrap()
    };
    let empty = NativeSessionOptionsV1::default();
    let run = |provider, prompt: &str, new: bool, conv: Option<&str>| {
        eprintln!("Starting {provider:?} {prompt}");
        start_local_turn(
            host,
            provider,
            &folder,
            prompt,
            new,
            if provider == Dsh && new {
                &options
            } else {
                &empty
            },
            conv,
        )
        .unwrap()
        .task_id
    };
    let released = || async {
        for _ in 0..200 {
            if !host.native_agents.lock().workspace_in_use(&folder) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("folder still held after native process exit");
    };
    let completed = |id: String| {
        let pair = &pair;
        let sid = &sid;
        let released = &released;
        async move {
            let status = pair.mac_task_ends(&id).await;
            assert_eq!(status.state, State::Completed, "{status:?}");
            released().await;
            sid(&id)
        }
    };
    let mut originals = vec![];
    let mut cross = vec![];
    for (sender, receiver) in [
        (Dsh, ClaudeCode),
        (ClaudeCode, Dsh),
        (Codex, Dsh),
        (Dsh, Codex),
    ] {
        let original = completed(run(
            sender,
            "Seed: leave both modules unfinished. Keep sentinel. Use red.",
            true,
            None,
        ))
        .await;
        let same = completed(run(
            sender,
            "Correction: use violet instead. Preserve sentinel.",
            false,
            None,
        ))
        .await;
        assert_eq!(original, same);
        for path in ["a.txt", "b.txt"] {
            assert_eq!(
                fs::read_to_string(folder.join(path)).unwrap(),
                "sentinel pending\n"
            )
        }
        let old = read(sender.id(), &original);
        assert_eq!(old.turns.len(), 2);
        assert!(old.turns[1].prompt.contains("violet"));
        let conv = format!("local-{}-{}", sender.id(), receiver.id());
        let key = conversation_key(&conv).unwrap();
        let source = SourceInputV1 {
            provider: sender.id().into(),
            session_id: original.clone(),
            title: "Modules".into(),
            location: SourceLocationV1::Local {
                folder: folder.to_string_lossy().into_owned(),
            },
        };
        host.sources
            .continue_with(&host.paths, &key, source, receiver.id(), "same folder")
            .unwrap();
        let next = completed(run(
            receiver,
            "Take over. Read both constraints and finish the files. Test them.",
            true,
            Some(&conv),
        ))
        .await;
        assert_ne!(original, next);
        let received = read(receiver.id(), &next);
        assert!(
            received.turns[0].prompt.contains("S1") && !received.turns[0].prompt.contains("violet")
        );
        assert!(
            received.turns[0].reply.contains("PASS"),
            "{:?}",
            received.turns
        );
        for path in ["a.txt", "b.txt"] {
            assert_eq!(
                fs::read_to_string(folder.join(path)).unwrap(),
                "sentinel violet\n"
            )
        }
        let again = completed(run(
            receiver,
            "Next round: check the tests again.",
            false,
            Some(&conv),
        ))
        .await;
        assert_eq!(again, next);
        let continued = read(receiver.id(), &next);
        assert_eq!(continued.turns.len(), 2);
        assert!(continued.turns[1].reply.contains("PASS"));
        assert_eq!(read(sender.id(), &original).turns, old.turns);
        let line = host.sources.conversation_lineage(&key).unwrap();
        assert_eq!(line.source.session_id, original);
        assert_eq!(line.session_id.as_deref(), Some(next.as_str()));
        let grant = host
            .sources
            .prepare_turn(
                host,
                &key,
                receiver.id(),
                &crate::sources::ConversationPlaceV1::Local {
                    folder: folder.to_string_lossy().into_owned(),
                },
                false,
            )
            .unwrap()
            .unwrap();
        let access = || {
            std::process::Command::new(&grant.tools.program)
                .envs(grant.tools.env())
                .args(["--maris-read", "read", "S1", "turn=2", "part=prompt"])
                .output()
                .unwrap()
        };
        let before = access();
        assert!(
            String::from_utf8_lossy(&before.stdout).contains("violet"),
            "{before:?}"
        );
        host.sources.detach(&key, None).unwrap();
        let after = access();
        assert!(
            !after.status.success() && !String::from_utf8_lossy(&after.stdout).contains("violet"),
            "{after:?}"
        );
        host.sources.not_started(&grant);
        assert!(host.sources.list(&key).is_empty());
        if sender != ClaudeCode && receiver != ClaudeCode {
            originals.push((sender, original));
        } else {
            cross.push((receiver, original));
        }
        eprintln!("Verified {sender:?} to {receiver:?}");
    }
    // Keep the shared folder outside the checkout's project settings.
    let remote = pair.root.join("shared");
    fs::create_dir(&remote).unwrap();
    pair.windows
        .runtime
        .native_agents
        .lock()
        .use_codex_for_test(Path::new(&env("MARIS_TEST_CODEX")));
    pair.windows.runtime.native_agents.lock().add_dsh_for_test();
    pair.windows_pins_mac();
    pair.share_folder(&remote, true, true).await;
    let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
        .scope_ref
        .clone();
    let target = pair.windows.host_ref().as_str().to_owned();
    let peer = &pair.windows.runtime;
    crate::runs::start_listener(peer);
    peer.sources.set_tools_program_for_test(program.clone());
    peer.native_agents
        .lock()
        .add_installed_claude_code_conversation_for_test(&program);
    for (receiver, original) in cross {
        let capability = if receiver == Dsh {
            crate::native_agent::DSH_CAPABILITY
        } else {
            crate::native_agent::CLAUDE_CODE_CONVERSATION_CAPABILITY
        };
        remote_handoff(&pair, &folder, &remote, &scope, &original, capability).await;
    }
    // Even an accepted, otherwise valid copy cannot inherit the original
    // folder's trust. Use inert project configuration and no Sources.
    let untrusted = pair.root.join("untrusted");
    fs::create_dir_all(untrusted.join(".claude")).unwrap();
    fs::write(untrusted.join(".claude/settings.json"), "{}").unwrap();
    let refused = crate::commands::propose_remote_workspace_movement_for(
        crate::native_agent::CLAUDE_CODE_CONVERSATION_CAPABILITY,
        host.clone(),
        target.clone(),
        untrusted.to_string_lossy().into_owned(),
        "This untrusted task must never start.".into(),
        ROOM.into(),
        None,
    )
    .await
    .unwrap();
    crate::commands::approve_remote_native_codex_workspace_movement_for(
        host.clone(),
        refused.movement_id,
        ROOM.into(),
        pair.windows.route_ref(),
    )
    .await
    .unwrap();
    pair.windows_review_appears(&refused.task_id).await;
    pair.windows_accepts(&refused.task_id).unwrap();
    let denied = pair.mac_task_ends(&refused.task_id).await;
    assert_eq!(denied.state, State::Failed, "{denied:?}");
    assert!(
        denied
            .result
            .as_deref()
            .unwrap_or_default()
            .contains("trust"),
        "{denied:?}"
    );
    eprintln!("Verified Claude trust refusal after movement Accept");
    // Stop a follow-up while the Messages endpoint is holding its response.
    let before_stop = completed(run(ClaudeCode, "Before interruption", true, None)).await;
    let interrupted = run(ClaudeCode, "Hold for cancellation", false, None);
    for _ in 0..200 {
        if folder.join("claude-waiting").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(folder.join("claude-waiting").exists());
    host.native_agents.lock().cancel_task(&interrupted).unwrap();
    released().await;
    assert_eq!(
        pair.mac_task_ends(&interrupted).await.state,
        State::Cancelled
    );
    assert_eq!(
        completed(run(ClaudeCode, "Recover Claude", false, None)).await,
        before_stop
    );
    let recovered = read(ClaudeCode.id(), &before_stop);
    assert_eq!(recovered.turns.last().unwrap().prompt, "Recover Claude");
    assert!(
        recovered
            .turns
            .iter()
            .filter(|turn| turn.prompt.contains("Hold for cancellation"))
            .count()
            <= 1
    );
    let id = completed(run(Dsh, "Inspect this session.", true, None)).await;
    let inspect =
        || sessions::inspect(&claude, &codex, std::slice::from_ref(&folder), "dsh", &id).unwrap();
    let observed = inspect().session;
    let recorded = observed.agent_config.unwrap();
    assert_eq!(
        format!(
            "{}/{}",
            recorded.model_provider.as_deref().unwrap_or_default(),
            recorded.model.as_deref().unwrap_or_default()
        ),
        model.id,
        "{recorded:?}"
    );
    let marker = observed.last_turn.marker.unwrap();
    let rejected = host
        .native_agents
        .lock()
        .start_dsh_turn(
            &folder,
            "Never sent",
            false,
            &NativeSessionOptionsV1 {
                model: Some("deepseek-official/unlisted-fixture".into()),
                effort: None,
            },
            None,
            Some((&id, &marker)),
        )
        .unwrap();
    let refused = pair.mac_task_ends(&rejected.task_id).await;
    assert_eq!(refused.state, State::Failed, "{refused:?}");
    assert!(refused
        .result
        .unwrap_or_default()
        .contains("does not offer"));
    released().await;
    assert_eq!(read("dsh", &id).turns.len(), 1);
    let resume = || {
        host.native_agents
            .lock()
            .start_dsh_turn(
                &folder,
                "Resume exactly",
                false,
                &empty,
                None,
                Some((&id, &marker)),
            )
            .unwrap()
            .task_id
    };
    assert_eq!(completed(resume()).await, id);
    assert_eq!(pair.mac_task_ends(&resume()).await.state, State::Failed);
    assert_eq!(read("dsh", &id).turns.len(), 2);
    released().await;
    let stopped = run(Dsh, "Stop fixture", true, None);
    for _ in 0..150 {
        if folder.join("waiting").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(folder.join("waiting").exists());
    assert!(start_local_turn(host, Dsh, &folder, "duplicate", false, &empty, None).is_err());
    host.native_agents.lock().cancel_task(&stopped).unwrap();
    for _ in 0..150 {
        if host
            .native_agents
            .lock()
            .task_status(&stopped)
            .unwrap()
            .code
            .as_deref()
            == Some("native_agent_cancelled")
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        host.native_agents
            .lock()
            .task_status(&stopped)
            .unwrap()
            .code
            .as_deref(),
        Some("native_agent_cancelled")
    );
    released().await;
    let lost = run(Dsh, "Disconnect fixture", true, None);
    let unknown = pair.mac_task_ends(&lost).await;
    assert_eq!(
        unknown.code.as_deref(),
        Some("native_agent_outcome_unknown")
    );
    assert!(start_local_turn(host, Dsh, &folder, "do not replay", false, &empty, None).is_err());
    assert_eq!(
        host.native_agents.lock().cancel_task(&lost).unwrap().state,
        State::Cancelled
    );
    released().await;
    assert_eq!(
        completed(run(Dsh, "Recover in place", false, None)).await,
        sid(&lost)
    );
    assert_eq!(
        read("dsh", &sid(&lost))
            .turns
            .iter()
            .filter(|t| t.prompt.contains("Disconnect fixture"))
            .count(),
        1
    );
    fs::write(folder.join("queue-input"), "yes").unwrap();
    let blocked = pair
        .mac_task_ends(&run(Dsh, "Never send this", true, None))
        .await;
    assert_eq!(blocked.state, State::Failed);
    assert!(
        blocked
            .result
            .as_deref()
            .unwrap_or_default()
            .contains("inbox"),
        "{blocked:?}"
    );
    assert!(!folder.join("unexpected-prompt").exists());
    fs::remove_file(folder.join("queue-input")).unwrap();
    released().await;
    // Four additional routes through the actual read service, using a
    // Claude transcript fixture and the two native sessions created above.
    let fixture =
        crate::native_agent::PairClaudeFixtureV1::install(&mut host.native_agents.lock(), &folder);
    let _existing = fixture.existing_session();
    host.native_agents
        .lock()
        .read_claude_sessions_at_for_test(&fixture.config());
    for (engine, id) in originals {
        for (from, to, session, expected) in [
            (engine, ClaudeCode, id.as_str(), "sentinel"),
            (
                ClaudeCode,
                engine,
                crate::native_agent::PAIR_EXISTING_SESSION,
                "PELICAN",
            ),
        ] {
            let key = conversation_key(&format!("offline-{}-{}", from.id(), to.id())).unwrap();
            let path = folder.to_string_lossy().into_owned();
            let source = SourceInputV1 {
                provider: from.id().into(),
                session_id: session.into(),
                title: "Original".into(),
                location: SourceLocationV1::Local {
                    folder: path.clone(),
                },
            };
            host.sources
                .continue_with(&host.paths, &key, source, to.id(), "same folder")
                .unwrap();
            let grant = host
                .sources
                .prepare_turn(
                    host,
                    &key,
                    to.id(),
                    &crate::sources::ConversationPlaceV1::Local { folder: path },
                    true,
                )
                .unwrap()
                .unwrap();
            assert!(!grant.note.as_deref().unwrap().contains(expected));
            let access = std::process::Command::new(&grant.tools.program)
                .envs(grant.tools.env())
                .args(["--maris-read", "read", "S1", "turn=1", "part=prompt"])
                .output()
                .unwrap();
            assert!(
                String::from_utf8_lossy(&access.stdout).contains(expected),
                "{access:?}"
            );
            host.sources.detach(&key, None).unwrap();
            host.sources.not_started(&grant);
            eprintln!("Verified Source {from:?} to {to:?}");
        }
    }
    let queued = crate::commands::start_remote_shared_turn(
        Dsh,
        host.clone(),
        ROOM.into(),
        pair.windows.route_ref(),
        target.clone(),
        scope,
        "Inspect remote".into(),
        false,
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(queued.state, State::Queued);
    pair.windows_review_appears(&queued.task_id).await;
    pair.windows_accepts(&queued.task_id).unwrap();
    let remote_status = pair.mac_task_ends(&queued.task_id).await;
    assert_eq!(remote_status.state, State::Completed, "{remote_status:?}");
    let remote_id = pair
        .windows
        .runtime
        .native_agents
        .lock()
        .peer_task_native_session(&queued.task_id, ROOM, pair.mac.host_ref().as_str())
        .unwrap()
        .session_id;
    use sessions::remote::{RemoteSessionOperationV1 as Operation, RemoteSessionQueryV1};
    let mut remote_session = None;
    for operation in [Operation::Models, Operation::Discover] {
        pair.mac_presents_identity().await.unwrap();
        let reply = pair
            .mac_session()
            .await
            .unwrap()
            .request_native_sessions(
                host.clone(),
                RemoteSessionQueryV1 {
                    schema_version: String::new(),
                    request_id: String::new(),
                    target_host_ref: String::new(),
                    operation,
                    provider: Some("dsh".into()),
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
            .unwrap();
        if let Some(list) = reply.models {
            assert!(list
                .iter()
                .any(|c| c.agent == "dsh" && !c.models.is_empty()));
        } else {
            remote_session = reply
                .discovery
                .unwrap()
                .sessions
                .into_iter()
                .find(|s| s.session_id == remote_id && s.provider == "dsh");
        }
    }
    crate::commands::reconcile_remote_native_agent_task_for(
        host.clone(),
        ROOM.into(),
        target.clone(),
        queued.task_id.clone(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        pair.mac_task_ends(&queued.task_id).await.state,
        State::Completed
    );
    let selected = remote_session.unwrap();
    let follow = crate::commands::continue_remote_native_session_for(
        host.clone(),
        ROOM.into(),
        pair.windows.route_ref(),
        target,
        selected.provider,
        selected.session_id,
        selected.scope_ref,
        "Inspect remote again".into(),
        selected.last_turn.marker,
        None,
    )
    .await
    .unwrap();
    pair.windows_review_appears(&follow.task_id).await;
    pair.windows_accepts(&follow.task_id).unwrap();
    let end = pair.mac_task_ends(&follow.task_id).await;
    assert_eq!(end.state, State::Completed, "{end:?}");
    assert_eq!(
        pair.windows
            .runtime
            .native_agents
            .lock()
            .peer_task_native_session(&follow.task_id, ROOM, pair.mac.host_ref().as_str())
            .unwrap()
            .session_id,
        remote_id
    );
    let log = read_remote_history(&pair, &remote, &remote_id);
    assert_eq!(log.turns.len(), 2);
}

fn read_remote_history(
    pair: &RuntimePairV1,
    workspace: &Path,
    id: &str,
) -> sessions::SourceHistoryV1 {
    let (claude, codex) = pair.windows.runtime.native_agents.lock().session_sources();
    sessions::source_history(&claude, &codex, &[workspace.to_owned()], "dsh", id).unwrap()
}

async fn remote_handoff(
    pair: &RuntimePairV1,
    folder: &Path,
    shared: &Path,
    scope: &str,
    original: &str,
    capability: &str,
) {
    use crate::native_agent::{movement_provider, NativeAgentWorkspaceMovementStateV1 as Movement};
    let host = &pair.mac.runtime;
    let peer = &pair.windows.runtime;
    let target = pair.windows.host_ref().as_str().to_owned();
    let receiver = movement_provider(capability).unwrap();
    let sender = if receiver == Dsh { ClaudeCode } else { Dsh };
    for moving in [true, false] {
        let conv = format!("pair-{}-{moving}", receiver.id());
        let key = conversation_key(&conv).unwrap();
        let source = SourceInputV1 {
            provider: sender.id().into(),
            session_id: original.into(),
            title: "Original".into(),
            location: SourceLocationV1::Local {
                folder: folder.to_string_lossy().into_owned(),
            },
        };
        host.sources
            .continue_with(
                &host.paths,
                &key,
                source.clone(),
                receiver.id(),
                "other Host",
            )
            .unwrap();
        let path = if moving {
            pair.root.join(&conv)
        } else {
            shared.to_owned()
        };
        fs::create_dir_all(&path).unwrap();
        for script in ["finish.sh", "check.sh"] {
            fs::copy(folder.join(script), path.join(script)).unwrap();
        }
        for file in ["a.txt", "b.txt"] {
            fs::write(path.join(file), "sentinel pending\n").unwrap();
        }
        let prompt = "Take over. Read both constraints and finish the files. Test them.";
        let (task, movement) = if moving {
            let proposed = crate::commands::propose_remote_workspace_movement_for(
                capability,
                host.clone(),
                target.clone(),
                path.to_string_lossy().into_owned(),
                prompt.into(),
                ROOM.into(),
                Some(conv.clone()),
            )
            .await
            .unwrap();
            assert_eq!(proposed.agent_id, capability);
            assert_eq!(proposed.state, Movement::AwaitingApproval);
            crate::commands::approve_remote_native_codex_workspace_movement_for(
                host.clone(),
                proposed.movement_id.clone(),
                ROOM.into(),
                pair.windows.route_ref(),
            )
            .await
            .unwrap();
            (proposed.task_id, Some(proposed.movement_id))
        } else {
            let queued = crate::commands::start_remote_shared_turn(
                receiver,
                host.clone(),
                ROOM.into(),
                pair.windows.route_ref(),
                target.clone(),
                scope.into(),
                prompt.into(),
                false,
                None,
                Some(conv.clone()),
            )
            .await
            .unwrap();
            (queued.task_id, None)
        };
        pair.windows_review_appears(&task).await;
        assert_eq!(
            peer.native_agents
                .lock()
                .task_status(&task)
                .unwrap()
                .agent_id,
            capability
        );
        assert_eq!(
            fs::read_to_string(path.join("a.txt")).unwrap(),
            "sentinel pending\n"
        );
        let relay = |id: &str| {
            let host_ref = pair.mac.host_ref();
            let id = id.to_owned();
            async move {
                let args = crate::sources::ToolArgsV1 {
                    source: Some("S1".into()),
                    turn: Some(2),
                    part: Some("prompt".into()),
                    ..Default::default()
                };
                crate::commands::relay_source_read(
                    peer,
                    ROOM,
                    host_ref.as_str(),
                    &id,
                    "read",
                    &args,
                )
                .await
            }
        };
        assert!(relay("native-agent:unrelated").await.is_err());
        assert!(relay(&task).await.unwrap().contains("violet"));
        host.sources.detach(&key, Some("S1")).unwrap();
        assert!(relay(&task)
            .await
            .unwrap()
            .contains("No sessions are attached"));
        host.sources.attach(&host.paths, &key, source).unwrap();
        pair.windows_accepts(&task).unwrap();
        assert!(pair.windows_accepts(&task).is_err());
        let done = pair.mac_task_ends(&task).await;
        assert_eq!(done.state, State::Completed, "{done:?}");
        assert_eq!(done.agent_id, capability);
        if let Some(id) = movement {
            for _ in 0..400 {
                if host
                    .native_agents
                    .lock()
                    .movement_status(&id)
                    .unwrap()
                    .state
                    == Movement::Completed
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            let status = host.native_agents.lock().movement_status(&id).unwrap();
            assert_eq!(status.state, Movement::Completed, "{status:?}");
            assert!(host.native_agents.lock().task_handoff(&task).unwrap().1);
        } else {
            let session = |id: &str| {
                peer.native_agents
                    .lock()
                    .peer_task_native_session(id, ROOM, pair.mac.host_ref().as_str())
                    .unwrap()
                    .session_id
            };
            let first = session(&task);
            crate::commands::reconcile_remote_native_agent_task_for(
                host.clone(),
                ROOM.into(),
                target.clone(),
                task.clone(),
                None,
            )
            .await
            .unwrap();
            let follow = crate::commands::start_remote_shared_turn(
                receiver,
                host.clone(),
                ROOM.into(),
                pair.windows.route_ref(),
                target.clone(),
                scope.into(),
                "Next round: check the tests again.".into(),
                true,
                None,
                Some(conv.clone()),
            )
            .await
            .unwrap();
            pair.windows_review_appears(&follow.task_id).await;
            pair.windows_accepts(&follow.task_id).unwrap();
            let end = pair.mac_task_ends(&follow.task_id).await;
            assert_eq!(end.state, State::Completed, "{end:?}");
            assert_eq!(first, session(&follow.task_id));
            let (claude, codex) = peer.native_agents.lock().session_sources();
            let history = sessions::source_history(
                &claude,
                &codex,
                &[shared.to_owned()],
                receiver.id(),
                &first,
            )
            .unwrap();
            assert_eq!(history.turns.len(), 2);
            assert!(
                history.turns.iter().all(|t| t.reply.contains("PASS")),
                "{:?}",
                history.turns
            );
            // A third turn runs under an actual grant in this disposable
            // pair. Revoke it while the model is waiting, then resume with
            // a new Accept, never by replaying the suspended prompt.
            pair.windows_gives_full_access();
            let (hold, marker) = if receiver == ClaudeCode {
                ("Hold for cancellation", folder.join("claude-waiting"))
            } else {
                ("Stop fixture", shared.join("waiting"))
            };
            let resume = |prompt: &str| {
                crate::commands::start_remote_shared_turn(
                    receiver,
                    host.clone(),
                    ROOM.into(),
                    pair.windows.route_ref(),
                    target.clone(),
                    scope.into(),
                    prompt.into(),
                    true,
                    None,
                    Some(conv.clone()),
                )
            };
            let held = resume(hold).await.unwrap();
            for _ in 0..200 {
                if marker.exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            assert!(
                marker.exists(),
                "{:?}",
                peer.native_agents.lock().task_status(&held.task_id)
            );
            fs::remove_file(marker).unwrap();
            crate::full_access::revoke_full_access(&peer.paths, ROOM).unwrap();
            crate::commands::end_full_access_operations(peer, ROOM);
            let cancelled = pair.mac_task_ends(&held.task_id).await;
            assert_eq!(cancelled.state, State::Cancelled, "{cancelled:?}");
            for _ in 0..300 {
                if !peer.native_agents.lock().workspace_in_use(shared) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            let restart = resume("Next round: check the tests after Stop.")
                .await
                .unwrap();
            pair.windows_review_appears(&restart.task_id).await;
            pair.windows_accepts(&restart.task_id).unwrap();
            let resumed = pair.mac_task_ends(&restart.task_id).await;
            assert_eq!(resumed.state, State::Completed, "{resumed:?}");
            assert_eq!(session(&restart.task_id), first);
            let recovered = sessions::source_history(
                &claude,
                &codex,
                &[shared.to_owned()],
                receiver.id(),
                &first,
            )
            .unwrap();
            assert!(recovered.turns.last().unwrap().reply.contains("PASS"));
            assert!(
                recovered
                    .turns
                    .iter()
                    .filter(|t| t.prompt.contains(hold))
                    .count()
                    <= 1
            );
        }
        for file in ["a.txt", "b.txt"] {
            assert_eq!(
                fs::read_to_string(path.join(file)).unwrap(),
                "sentinel violet\n",
                "{done:?}"
            );
        }
        host.sources.detach(&key, None).unwrap();
        assert!(host.sources.list(&key).is_empty());
        eprintln!("Verified two Hosts {sender:?} to {receiver:?}, movement={moving}");
    }
}
