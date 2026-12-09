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
    assert!(runs.profile_for(ProviderV1::Codex, &inside).is_none(), "nothing passed before the user authorises a default");
    assert!(runs.set_execution_default(Some(ExecutionProfileV1::unattended_engineering()), false).is_err(), "only after confirmation");
    runs.set_execution_default(Some(ExecutionProfileV1::unattended_engineering()), true).unwrap();
    let before = runs.profile_for(ProviderV1::Codex, &inside).unwrap();
    assert!(!before.codex.network_access, "a preset never turns network on");
    assert!(runs.set_codex_network_folder(&project.to_string_lossy(), true, false).is_err());
    runs.set_codex_network_folder(&project.to_string_lossy(), true, true).unwrap();
    assert!(runs.profile_for(ProviderV1::Codex, &inside).unwrap().codex.network_access, "a folder inside the grant");
    assert!(!runs.profile_for(ProviderV1::Codex, &root.canonicalize().unwrap()).unwrap().codex.network_access);
    assert!(!runs.profile_for(ProviderV1::ClaudeCode, &inside).unwrap().codex.network_access);
    runs.set_codex_network_folder(&project.to_string_lossy(), false, false).unwrap();
    assert!(!runs.profile_for(ProviderV1::Codex, &inside).unwrap().codex.network_access);
    runs.set_execution_default(None, false).unwrap();
    assert!(runs.profile_for(ProviderV1::Codex, &inside).is_none(), "revoking ends it from the next turn");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_local_run_end_is_told_with_its_leftover_commands_and_other_runs_are_not() {
    let runs = RunsV1::default();
    let ended = |task: &str, state, code: Option<&str>| TurnEndedV1 {
        task_id: task.into(),
        capability_id: "codex".into(),
        workspace: None,
        state,
        code: code.map(str::to_owned),
        output: None,
        activity: None,
    };
    assert!(runs.ended(&ended("peer-task", NativeAgentTaskStateV1::Completed, None)).is_empty(), "only runs this user started here");
    for (task, state, code, kind) in [
        ("a", NativeAgentTaskStateV1::Completed, None, "finished"),
        ("b", NativeAgentTaskStateV1::Failed, None, "failed"),
        ("c", NativeAgentTaskStateV1::Interrupted, Some("native_agent_outcome_unknown"), "unknown"),
    ] {
        runs.local.lock().insert(task.into(), LocalRunV1 { provider: ProviderV1::Codex, workspace: PathBuf::from("/work/api") });
        let items = runs.ended(&ended(task, state, code));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, kind);
        assert_eq!(items[0].place, "api");
        assert!(runs.local.lock().get(task).is_none(), "told once");
    }
    runs.local.lock().insert("d".into(), LocalRunV1 { provider: ProviderV1::ClaudeCode, workspace: PathBuf::from("/work/web") });
    assert!(runs.ended(&ended("d", NativeAgentTaskStateV1::Cancelled, None)).is_empty(), "the user stopped it");
}
