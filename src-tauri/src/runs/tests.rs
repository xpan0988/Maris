use super::*;

#[test]
fn a_profile_passes_network_for_codex_only_in_a_granted_folder_and_only_with_a_sandbox() {
    let root = std::env::temp_dir().join(format!("pastey-runs-{}", uuid::Uuid::new_v4()));
    let project = root.join("project");
    let inside = project.join("app");
    std::fs::create_dir_all(&inside).unwrap();
    let project = project.canonicalize().unwrap();
    let inside = inside.canonicalize().unwrap();
    let runs = RunsV1::default();
    assert!(
        runs.profile_for(ProviderV1::Codex, &inside).is_none(),
        "nothing passed before the user authorises a default"
    );
    assert!(
        runs.set_execution_default(Some(ExecutionProfileV1::unattended_engineering()), false)
            .is_err(),
        "only after confirmation"
    );
    runs.set_execution_default(Some(ExecutionProfileV1::unattended_engineering()), true)
        .unwrap();
    let before = runs.profile_for(ProviderV1::Codex, &inside).unwrap();
    assert!(
        !before.codex.network_access,
        "a preset never turns network on"
    );
    assert!(runs
        .set_codex_network_folder(&project.to_string_lossy(), true, false)
        .is_err());
    runs.set_codex_network_folder(&project.to_string_lossy(), true, true)
        .unwrap();
    assert!(
        runs.profile_for(ProviderV1::Codex, &inside)
            .unwrap()
            .codex
            .network_access,
        "a folder inside the grant"
    );
    assert!(
        !runs
            .profile_for(ProviderV1::Codex, &root.canonicalize().unwrap())
            .unwrap()
            .codex
            .network_access
    );
    assert!(
        !runs
            .profile_for(ProviderV1::ClaudeCode, &inside)
            .unwrap()
            .codex
            .network_access
    );
    runs.set_codex_network_folder(&project.to_string_lossy(), false, false)
        .unwrap();
    assert!(
        !runs
            .profile_for(ProviderV1::Codex, &inside)
            .unwrap()
            .codex
            .network_access
    );
    runs.set_execution_default(None, false).unwrap();
    assert!(
        runs.profile_for(ProviderV1::Codex, &inside).is_none(),
        "revoking ends it from the next turn"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_local_run_end_is_told_with_its_leftover_commands_and_other_runs_are_not() {
    let runs = RunsV1::default();
    let ended = |task: &str, state, code: Option<&str>| TurnEndedV1 {
        task_id: task.into(),
        state,
        code: code.map(str::to_owned),
        activity: None,
    };
    assert!(
        runs.ended(
            &ended("peer-task", NativeAgentTaskStateV1::Completed, None),
            "host:test"
        )
        .is_empty(),
        "only runs this user started here"
    );
    for (task, state, code, kind) in [
        ("a", NativeAgentTaskStateV1::Completed, None, "finished"),
        ("b", NativeAgentTaskStateV1::Failed, None, "failed"),
        (
            "c",
            NativeAgentTaskStateV1::Interrupted,
            Some("native_agent_outcome_unknown"),
            "unknown",
        ),
    ] {
        runs.local.lock().insert(
            task.into(),
            LocalRunV1 {
                provider: ProviderV1::Codex,
                workspace: PathBuf::from("/work/api"),
                conversation: None,
            },
        );
        let items = runs.ended(&ended(task, state, code), "host:test");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, kind);
        assert_eq!(items[0].place, "api");
        assert_eq!(
            items[0].link.as_deref(),
            Some(crate::runs::notify::item_link("host:test", &format!("{kind}:{task}")).as_str())
        );
        assert!(runs.local.lock().get(task).is_none(), "told once");
    }
    runs.local.lock().insert(
        "d".into(),
        LocalRunV1 {
            provider: ProviderV1::ClaudeCode,
            workspace: PathBuf::from("/work/web"),
            conversation: None,
        },
    );
    assert!(
        runs.ended(
            &ended("d", NativeAgentTaskStateV1::Cancelled, None),
            "host:test"
        )
        .is_empty(),
        "the user stopped it"
    );
}

#[test]
fn an_ended_run_waits_to_be_seen_unless_maris_was_in_front() {
    let runs = RunsV1::default();
    let end = |task: &str, state| {
        runs.local.lock().insert(
            task.into(),
            LocalRunV1 {
                provider: ProviderV1::Codex,
                workspace: PathBuf::from("/work/api"),
                conversation: None,
            },
        );
        runs.ended(
            &TurnEndedV1 {
                task_id: task.into(),
                state,
                code: None,
                activity: None,
            },
            "host:test",
        );
    };
    end("a", NativeAgentTaskStateV1::Completed);
    end("b", NativeAgentTaskStateV1::Failed);
    end("c", NativeAgentTaskStateV1::Cancelled);
    let unseen = runs.unseen();
    assert_eq!(
        unseen
            .iter()
            .map(|run| (run.task_id.as_str(), run.kind))
            .collect::<Vec<_>>(),
        [("b", "failed"), ("a", "finished")]
    );
    assert_eq!(
        (unseen[0].place.as_str(), unseen[0].agent.as_str()),
        ("api", "GPT")
    );
    assert!(runs.seen("a"));
    assert!(!runs.seen("a"), "seen once");
    assert_eq!(runs.unseen().len(), 1);

    // Shown at the desk while Maris is in front: seen as it ends.
    runs.set_focused(true);
    end("d", NativeAgentTaskStateV1::Completed);
    assert_eq!(runs.unseen().len(), 1);
    runs.set_focused(false);

    // Bounded: the oldest unseen ends are dropped.
    for index in 0..UNSEEN_KEPT + 3 {
        end(&format!("many-{index}"), NativeAgentTaskStateV1::Completed);
    }
    let unseen = runs.unseen();
    assert_eq!(unseen.len(), UNSEEN_KEPT);
    assert_eq!(unseen[0].task_id, format!("many-{}", UNSEEN_KEPT + 2));
}
