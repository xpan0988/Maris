use std::path::PathBuf;

use uuid::Uuid;

use super::*;

fn query(operation: RemoteSessionOperationV1) -> RemoteSessionQueryV1 {
    RemoteSessionQueryV1 {
        schema_version: NATIVE_SESSION_SCHEMA.into(),
        request_id: Uuid::new_v4().to_string(),
        target_host_ref: "host:windows".into(),
        operation,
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
    }
}

#[test]
fn queries_are_bounded_and_inspection_names_one_session() {
    validate_query(&query(RemoteSessionOperationV1::Discover)).unwrap();
    let mut bad = query(RemoteSessionOperationV1::Discover);
    bad.provider = Some("gemini".into());
    assert!(validate_query(&bad).is_err());
    let mut bad = query(RemoteSessionOperationV1::Discover);
    bad.text = Some("x".repeat(201));
    assert!(validate_query(&bad).is_err());
    let mut bad = query(RemoteSessionOperationV1::Discover);
    bad.scope_ref = Some("/Users/me/Pastey".into());
    assert!(validate_query(&bad).is_err());
    let mut bad = query(RemoteSessionOperationV1::Inspect);
    assert!(
        validate_query(&bad).is_err(),
        "inspection needs provider and id"
    );
    bad.provider = Some(PROVIDER_CODEX.into());
    bad.session_id = Some("../../etc".into());
    assert!(validate_query(&bad).is_err());
    let mut bad = query(RemoteSessionOperationV1::Discover);
    bad.schema_version = "other".into();
    assert!(validate_query(&bad).is_err());
}

/// An older Host listed only readable folders and no capabilities.
#[test]
fn an_older_hosts_scope_reads_as_readable_without_agent_requests() {
    let scope: RemoteScopeV1 = serde_json::from_value(serde_json::json!({
        "scopeRef": "scope:0123456789abcdef", "label": "Pastey", "shareExcerpts": false
    }))
    .unwrap();
    assert!(scope.read_sessions && !scope.agent_requests && scope.expires_at.is_none());
}

#[test]
fn path_like_text_is_redacted_on_both_platforms() {
    assert_eq!(
        redact_paths("Using /Users/me/Pastey now"),
        "Using <path> now"
    );
    assert_eq!(
        redact_paths(r"at C:\Users\me\proj and D:"),
        "at <path> and D:"
    );
    assert_eq!(redact_paths(r"\\server\share is gone"), "<path> is gone");
    assert_eq!(
        redact_paths("No live process holds it."),
        "No live process holds it."
    );
}

#[test]
fn a_device_without_a_permission_learns_nothing() {
    let claude = ClaudeSessionSourceV1::installed();
    let codex = CodexSessionSourceV1::new(PathBuf::from("/nonexistent/codex"), vec![]);
    let answer = answer(
        &query(RemoteSessionOperationV1::Discover),
        &[],
        &claude,
        &codex,
        "host:windows",
    );
    assert_eq!(answer.outcome, RemoteSessionOutcomeV1::NotAuthorized);
    assert!(answer.scopes.is_empty() && answer.discovery.is_none() && answer.snapshot.is_none());
    validate_response(&answer).unwrap();
}

#[test]
fn the_requester_accepts_only_answers_to_its_own_queries_from_their_host() {
    let mut pending = PendingSessionQueriesV1::default();
    let mut answer = RemoteSessionResponseV1 {
        schema_version: NATIVE_SESSION_SCHEMA.into(),
        request_id: "req-1".into(),
        source_host_ref: "host:windows".into(),
        outcome: RemoteSessionOutcomeV1::Ok,
        scopes: vec![],
        discovery: None,
        snapshot: None,
        full_access: false,
        detail: None,
        models: None,
        text: None,
        task_session: None,
    };
    assert!(
        pending
            .record("room", "host:windows", answer.clone())
            .is_err(),
        "unsolicited"
    );
    pending.register("req-1", "room", "host:windows");
    assert!(pending
        .record("other-room", "host:windows", answer.clone())
        .is_err());
    assert!(pending
        .record("room", "host:other", answer.clone())
        .is_err());
    answer.source_host_ref = "host:other".into();
    assert!(
        pending
            .record("room", "host:windows", answer.clone())
            .is_err(),
        "claims another Host"
    );
    answer.source_host_ref = "host:windows".into();
    assert!(pending.take("req-1").is_none(), "nothing yet");
    pending
        .record("room", "host:windows", answer.clone())
        .unwrap();
    assert!(
        pending
            .record("room", "host:windows", answer.clone())
            .is_err(),
        "only once"
    );
    assert_eq!(pending.take("req-1"), Some(answer));
    assert!(pending.take("req-1").is_none());
}

#[cfg(unix)]
mod with_claude_store {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::*;
    use crate::native_agent::sessions::claude::project_dir;

    const SESSION: &str = "77777777-7777-4777-8777-777777777777";

    struct StoreV1 {
        root: PathBuf,
        workspace: PathBuf,
        config: PathBuf,
        cli: PathBuf,
    }

    impl Drop for StoreV1 {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn line(
        kind: &str,
        workspace: &Path,
        at: &str,
        content: serde_json::Value,
        stop: Option<&str>,
    ) -> String {
        let mut message = serde_json::json!({"role": kind, "content": content});
        if let Some(stop) = stop {
            message["stop_reason"] = stop.into();
        }
        format!(
            "{}\n",
            serde_json::json!({"type": kind, "cwd": workspace, "entrypoint": "cli", "timestamp": at, "message": message})
        )
    }

    fn store(sessions: usize) -> StoreV1 {
        let root = std::env::temp_dir().join(format!("pastey-remote-sessions-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let workspace = root.join("Pastey");
        fs::create_dir(&workspace).unwrap();
        let config = root.join("claude-config");
        let dir = project_dir(&config, &workspace);
        fs::create_dir_all(&dir).unwrap();
        let secret = format!("{}/secret/plan.md", root.display());
        for index in 0..sessions {
            let id = if index == 0 {
                SESSION.to_owned()
            } else {
                format!("77777777-7777-4777-8777-{index:012}")
            };
            let body = [
                line("user", &workspace, "2026-10-18T01:00:00Z", format!("Fix {} the bug described in {secret} please, carefully and completely with tests and docs", "x".repeat(40)).into(), None),
                line(
                    "assistant",
                    &workspace,
                    "2026-10-18T01:00:05Z",
                    serde_json::json!([
                        {"type": "tool_use", "id": "t1", "name": "Edit", "input": {"file_path": format!("{}/src/lib.rs", workspace.display())}},
                        {"type": "tool_use", "id": "t2", "name": "Write", "input": {"file_path": secret}}
                    ]),
                    Some("tool_use"),
                ),
                // As Claude Code records a reply: the model that answered
                // and the request's effort level.
                format!("{}\n", serde_json::json!({"type": "assistant", "cwd": workspace, "entrypoint": "cli", "timestamp": "2026-10-18T01:00:09Z",
                    "effort": "high", "message": {"role": "assistant", "model": "claude-opus-5-5", "stop_reason": "end_turn",
                    "content": [{"type": "text", "text": format!("Done. I edited {}/src/lib.rs and all tests pass.", workspace.display())}]}})),
            ]
            .concat();
            fs::write(dir.join(format!("{id}.jsonl")), body).unwrap();
        }
        let cli = root.join("claude-fixture");
        fs::write(&cli, "#!/bin/sh\n[ \"$1\" = agents ] && printf '[]'\n").unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
        StoreV1 {
            root,
            workspace,
            config,
            cli,
        }
    }

    fn scope(store: &StoreV1, excerpts: bool) -> SessionReadScopeV1 {
        SessionReadScopeV1 {
            scope_ref: "scope:0123456789abcdef".into(),
            workspace: store.workspace.clone(),
            label: "Pastey".into(),
            read_sessions: true,
            share_excerpts: excerpts,
            agent_requests: false,
            agent_reads: false,
            expires_at: storage_now() + 3_600,
            full_access: false,
        }
    }

    fn storage_now() -> i64 {
        crate::storage::now_ts()
    }

    /// A folder shared only for agent requests is listed, with what it
    /// allows, but its sessions are never looked at or sent.
    #[test]
    fn a_folder_shared_without_reading_is_listed_but_its_sessions_are_not() {
        let store = store(2);
        let (claude, codex) = sources(&store);
        let run_only = SessionReadScopeV1 {
            read_sessions: false,
            share_excerpts: true,
            agent_requests: true,
            ..scope(&store, false)
        };
        for operation in [
            RemoteSessionOperationV1::Discover,
            RemoteSessionOperationV1::Workspaces,
        ] {
            let answer = answer(
                &query(operation),
                std::slice::from_ref(&run_only),
                &claude,
                &codex,
                "host:windows",
            );
            validate_response(&answer).unwrap();
            assert!(answer.discovery.is_none(), "{operation:?}");
            assert_eq!(answer.scopes.len(), 1);
            assert!(!answer.scopes[0].read_sessions && answer.scopes[0].agent_requests);
        }
        let discover = answer(
            &query(RemoteSessionOperationV1::Discover),
            std::slice::from_ref(&run_only),
            &claude,
            &codex,
            "host:windows",
        );
        assert_eq!(discover.outcome, RemoteSessionOutcomeV1::NotAuthorized);
        let mut inspect = query(RemoteSessionOperationV1::Inspect);
        inspect.provider = Some(PROVIDER_CLAUDE_CODE.into());
        inspect.session_id = Some(SESSION.into());
        let inspected = answer(&inspect, &[run_only], &claude, &codex, "host:windows");
        assert_eq!(inspected.outcome, RemoteSessionOutcomeV1::NotAuthorized);
        assert!(inspected.snapshot.is_none());
        // Listing the shared workspaces looks at no session at all.
        let listed = answer(
            &query(RemoteSessionOperationV1::Workspaces),
            &[scope(&store, false)],
            &claude,
            &codex,
            "host:windows",
        );
        assert_eq!(listed.outcome, RemoteSessionOutcomeV1::Ok);
        assert!(listed.discovery.is_none() && listed.snapshot.is_none());
        assert!(listed.scopes[0].read_sessions && !listed.scopes[0].agent_requests);
    }

    fn sources(store: &StoreV1) -> (ClaudeSessionSourceV1, CodexSessionSourceV1) {
        (
            ClaudeSessionSourceV1::at(&store.config, Some(&store.cli)),
            // No Codex here: its provider reports why, without a path.
            CodexSessionSourceV1::new(store.root.join("missing-codex"), vec![]),
        )
    }

    #[test]
    fn legacy_discovery_keeps_its_two_providers() {
        let store = store(1);
        let (claude, codex) = sources(&store);
        let mut request = query(RemoteSessionOperationV1::Discover);
        for expected in [2, 3] {
            validate_query(&request).unwrap();
            let reply = answer(
                &request,
                &[scope(&store, false)],
                &claude,
                &codex,
                "host:windows",
            );
            validate_response(&reply).unwrap();
            let providers = reply.discovery.unwrap().providers;
            assert_eq!(providers.len(), expected);
            assert_eq!(providers.iter().any(|p| p.provider == "dsh"), expected == 3);
            request.request_id = format!("{DSH_REQUEST_PREFIX}{}", request.request_id);
        }
    }

    #[test]
    fn discovery_names_workspaces_by_label_and_sends_no_path() {
        let store = store(3);
        let (claude, codex) = sources(&store);
        let answer = answer(
            &query(RemoteSessionOperationV1::Discover),
            &[scope(&store, false)],
            &claude,
            &codex,
            "host:windows",
        );
        validate_response(&answer).unwrap();
        assert_eq!(answer.outcome, RemoteSessionOutcomeV1::Ok);
        let discovery = answer.discovery.as_ref().unwrap();
        assert_eq!(discovery.sessions.len(), 3);
        let session = &discovery.sessions[0];
        assert_eq!(
            (session.workspace_label.as_str(), session.scope_ref.as_str()),
            ("Pastey", "scope:0123456789abcdef")
        );
        assert!(session.title.as_ref().unwrap().chars().count() <= 80);
        assert_eq!(
            session.status,
            SessionStatusV1::Completed,
            "Claude Code's registry lists nothing"
        );
        let wire = serde_json::to_string(&answer).unwrap();
        assert!(
            !wire.contains(store.root.to_str().unwrap()),
            "no folder path leaves the Host: {wire}"
        );
        assert!(discovery
            .providers
            .iter()
            .any(|provider| provider.provider == PROVIDER_CODEX && !provider.history_readable));

        // What each session recorded travels with it, as identifiers only;
        // the native default of the one shared folder travels with its
        // provider, kept apart. Claude Code's default is not knowable.
        let config = session.agent_config.as_ref().unwrap();
        assert_eq!(
            (
                config.scope,
                config.model.as_deref(),
                config.reasoning_effort.as_deref()
            ),
            (
                AgentConfigScopeV1::Session,
                Some("claude-opus-5-5"),
                Some("high")
            )
        );
        let claude_default = discovery
            .providers
            .iter()
            .find(|provider| provider.provider == PROVIDER_CLAUDE_CODE)
            .and_then(|provider| provider.native_default.as_ref())
            .unwrap();
        assert_eq!(
            (claude_default.scope, claude_default.model.as_deref()),
            (AgentConfigScopeV1::NativeDefault, None)
        );

        // A Host's answer with a forged configuration is refused whole: a
        // path-shaped value, another provider's report, or a default
        // passed off as a session's.
        let forge = |change: &dyn Fn(&mut RemoteSessionResponseV1)| {
            let mut forged = answer.clone();
            change(&mut forged);
            validate_response(&forged).is_err()
        };
        assert!(forge(&|a| a.discovery.as_mut().unwrap().sessions[0]
            .agent_config
            .as_mut()
            .unwrap()
            .model =
            Some("/Users/me/.claude/settings.json".into())));
        assert!(forge(&|a| a.discovery.as_mut().unwrap().sessions[0]
            .agent_config
            .as_mut()
            .unwrap()
            .agent = PROVIDER_CODEX.into()));
        assert!(forge(&|a| a.discovery.as_mut().unwrap().sessions[0]
            .agent_config
            .as_mut()
            .unwrap()
            .scope = AgentConfigScopeV1::NativeDefault));
        assert!(forge(&|a| {
            let provider = a
                .discovery
                .as_mut()
                .unwrap()
                .providers
                .iter_mut()
                .find(|p| p.provider == PROVIDER_CLAUDE_CODE)
                .unwrap();
            provider.native_default.as_mut().unwrap().scope = AgentConfigScopeV1::Session;
        }));
        assert!(forge(&|a| a.discovery.as_mut().unwrap().sessions[0]
            .agent_config
            .as_mut()
            .unwrap()
            .note = Some("x\u{7}".into())));
        // An answer from a Host that reports no configuration still reads.
        let mut older = answer.clone();
        for session in &mut older.discovery.as_mut().unwrap().sessions {
            session.agent_config = None;
        }
        let wire = serde_json::to_value(&older).unwrap();
        assert!(wire.pointer("/discovery/sessions/0/agentConfig").is_none());
        validate_response(&serde_json::from_value(wire).unwrap()).unwrap();
    }

    #[test]
    fn a_snapshot_without_excerpt_permission_carries_no_conversation_text() {
        let store = store(1);
        let (claude, codex) = sources(&store);
        let mut inspect = query(RemoteSessionOperationV1::Inspect);
        inspect.provider = Some(PROVIDER_CLAUDE_CODE.into());
        inspect.session_id = Some(SESSION.into());
        let answer = answer(
            &inspect,
            &[scope(&store, false)],
            &claude,
            &codex,
            "host:windows",
        );
        validate_response(&answer).unwrap();
        let snapshot = answer.snapshot.unwrap();
        assert!(!snapshot.excerpts_shared && snapshot.recent.is_empty());
        assert_eq!(
            snapshot.activity.changed_files,
            ["src/lib.rs"],
            "relative to the workspace"
        );
        assert_eq!(
            snapshot.activity.changed_elsewhere, 1,
            "a file outside it is only counted"
        );
        assert!(snapshot
            .evidence
            .iter()
            .any(|evidence| evidence.basis == EvidenceBasisV1::Unknown));
        assert!(!serde_json::to_string(&snapshot)
            .unwrap()
            .contains(store.root.to_str().unwrap()));
    }

    #[test]
    fn excerpts_when_permitted_are_short_and_path_free() {
        let store = store(1);
        let (claude, codex) = sources(&store);
        let mut inspect = query(RemoteSessionOperationV1::Inspect);
        inspect.provider = Some(PROVIDER_CLAUDE_CODE.into());
        inspect.session_id = Some(SESSION.into());
        let answer = answer(
            &inspect,
            &[scope(&store, true)],
            &claude,
            &codex,
            "host:windows",
        );
        validate_response(&answer).unwrap();
        let snapshot = answer.snapshot.unwrap();
        assert!(snapshot.excerpts_shared);
        assert!(!snapshot.recent.is_empty() && snapshot.recent.len() <= 4);
        assert!(snapshot
            .recent
            .iter()
            .all(|entry| entry.text.chars().count() <= 301
                && !entry.text.contains(store.root.to_str().unwrap())));
        assert_eq!(
            snapshot.recent.last().map(|entry| entry.role.as_str()),
            Some("agent_claim")
        );
    }

    #[test]
    fn another_workspace_or_an_unknown_session_is_not_found_and_a_named_scope_must_be_permitted() {
        let store = store(1);
        let (claude, codex) = sources(&store);
        let mut inspect = query(RemoteSessionOperationV1::Inspect);
        inspect.provider = Some(PROVIDER_CLAUDE_CODE.into());
        inspect.session_id = Some("88888888-8888-4888-8888-888888888888".into());
        assert_eq!(
            answer(
                &inspect,
                &[scope(&store, false)],
                &claude,
                &codex,
                "host:windows"
            )
            .outcome,
            RemoteSessionOutcomeV1::NotFound
        );
        let mut discover = query(RemoteSessionOperationV1::Discover);
        discover.scope_ref = Some("scope:ffffffffffffffff".into());
        assert_eq!(
            answer(
                &discover,
                &[scope(&store, false)],
                &claude,
                &codex,
                "host:windows"
            )
            .outcome,
            RemoteSessionOutcomeV1::NotAuthorized
        );
    }

    #[test]
    fn a_large_discovery_stays_inside_one_event() {
        let store = store(60);
        let (claude, codex) = sources(&store);
        let answer = answer(
            &query(RemoteSessionOperationV1::Discover),
            &[scope(&store, false)],
            &claude,
            &codex,
            "host:windows",
        );
        validate_response(&answer).unwrap();
        let discovery = answer.discovery.as_ref().unwrap();
        assert!(discovery.truncated && discovery.sessions.len() <= 50);
        assert!(serde_json::to_vec(&answer).unwrap().len() < 56 * 1024);
    }
}

#[test]
fn opening_a_folder_names_one_bounded_path_and_only_that_operation_carries_one() {
    let mut open = query(RemoteSessionOperationV1::OpenFolder);
    assert!(validate_query(&open).is_err(), "names no folder");
    open.folder = Some("   ".into());
    assert!(validate_query(&open).is_err());
    open.folder = Some(format!("/{}", "x".repeat(1100)));
    assert!(validate_query(&open).is_err());
    open.folder = Some("C:\\Users\\me\\REPZ\n".into());
    assert!(validate_query(&open).is_err());
    open.folder = Some("C:\\Users\\me\\REPZ".into());
    validate_query(&open).unwrap();
    let mut discover = query(RemoteSessionOperationV1::Discover);
    discover.folder = Some("/Users/me/REPZ".into());
    assert!(validate_query(&discover).is_err());
    // An older answer without the new fields still reads; a new one says
    // Full Access only when it is given.
    let wire = serde_json::json!({
        "schemaVersion": NATIVE_SESSION_SCHEMA,
        "requestId": "req-1",
        "sourceHostRef": "host:windows",
        "outcome": "ok",
        "scopes": [],
    });
    let older: RemoteSessionResponseV1 = serde_json::from_value(wire).unwrap();
    assert!(!older.full_access && older.detail.is_none());
    let encoded = serde_json::to_value(&older).unwrap();
    assert!(encoded.get("fullAccess").is_none() && encoded.get("detail").is_none());
    // A refusal says why without the folder's path.
    let refused = folder_refused(
        &open,
        "host:windows",
        "C:\\Users\\me\\REPZ is too broad to share.",
    );
    assert_eq!(refused.outcome, RemoteSessionOutcomeV1::FolderRefused);
    let detail = refused.detail.clone().unwrap();
    assert!(!detail.contains("Users"), "{detail}");
    validate_response(&refused).unwrap();
}

/// A fake Codex whose app-server answers `model/list`, and a fake Claude
/// Code that answers the stream-json `initialize` control request.
#[cfg(unix)]
fn fake_agents(root: &std::path::Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(root).unwrap();
    let codex = root.join("codex");
    std::fs::write(
        &codex,
        r#"#!/bin/sh
if [ "$1" = "--version" ]; then echo "codex-cli 0.163.0"; exit 0; fi
if [ "$2" = "--help" ]; then exit 0; fi
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/^{"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*) printf '{"id":%s,"result":{"userAgent":"x/0.163.0"}}\n' "$id" ;;
    *'"method":"model/list"'*) printf '{"id":%s,"result":{"data":[{"id":"gpt-6.1-sol","model":"gpt-6.1-sol","displayName":"GPT-6.1-Sol","description":"Workhorse in /Users/me/x","hidden":false,"isDefault":true,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fast"}]},{"id":"secret","displayName":"Hidden","description":"","hidden":true,"isDefault":false,"defaultReasoningEffort":"low","supportedReasoningEfforts":[]}],"nextCursor":null}}\n' "$id" ;;
  esac
done
"#,
    )
    .unwrap();
    let claude = root.join("claude");
    std::fs::write(
        &claude,
        r#"#!/bin/sh
printf '%s\n' "$*" >> "$(dirname "$0")/claude-args"
while IFS= read -r line; do
  case "$line" in
    *'"subtype":"initialize"'*)
      rid=$(printf '%s' "$line" | sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
      printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"account":{"email":"someone@example.com"},"models":[{"value":"sonnet","resolvedModel":"claude-sonnet-5-5","displayName":"Sonnet","description":"Efficient","supportsEffort":true,"supportedEffortLevels":["low","high"]}]}}}\n' "$rid" ;;
  esac
done
"#,
    )
    .unwrap();
    for program in [&codex, &claude] {
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    (codex, claude)
}

#[cfg(unix)]
#[test]
fn a_hosts_models_go_only_to_a_device_that_may_run_agents_there() {
    let root = std::env::temp_dir().join(format!("pastey-models-{}", Uuid::new_v4()));
    let (codex_cli, claude_cli) = fake_agents(&root);
    let claude = ClaudeSessionSourceV1::at(&root, Some(&claude_cli));
    let codex = CodexSessionSourceV1::new(codex_cli, vec![]);
    let shared = |agent_requests: bool| crate::session_read_access::SessionReadScopeV1 {
        scope_ref: "scope:0123456789abcdef".into(),
        workspace: root.clone(),
        label: "Pastey".into(),
        read_sessions: true,
        share_excerpts: false,
        agent_requests,
        agent_reads: false,
        expires_at: crate::storage::now_ts() + 3_600,
        full_access: false,
    };
    let mut asked = query(RemoteSessionOperationV1::Models);
    asked.refresh = Some(true);
    validate_query(&asked).unwrap();

    // Reading sessions alone does not tell what the Agents offer.
    let refused = answer(&asked, &[shared(false)], &claude, &codex, "host:windows");
    assert_eq!(refused.outcome, RemoteSessionOutcomeV1::NotAuthorized);
    assert!(refused.models.is_none());
    validate_response(&refused).unwrap();

    let models = answer(&asked, &[shared(true)], &claude, &codex, "host:windows");
    assert_eq!(models.outcome, RemoteSessionOutcomeV1::Ok);
    validate_response(&models).unwrap();
    let catalogs = models.models.as_ref().unwrap();
    let codex_list = catalogs.iter().find(|c| c.agent == PROVIDER_CODEX).unwrap();
    assert_eq!(codex_list.models.len(), 1, "hidden models are not offered");
    assert_eq!(codex_list.models[0].id, "gpt-6.1-sol");
    let claude_list = catalogs
        .iter()
        .find(|c| c.agent == PROVIDER_CLAUDE_CODE)
        .unwrap();
    assert_eq!(
        claude_list.state,
        crate::native_agent::model_catalog::ModelCatalogStateV1::Reported
    );
    assert_eq!(
        claude_list.models[0].resolves_to.as_deref(),
        Some("claude-sonnet-5-5")
    );
    // Nothing else of Claude Code's answer, and no path, leaves the Host.
    let wire = serde_json::to_string(&models).unwrap();
    assert!(
        !wire.contains("someone@example.com") && !wire.contains("/Users/me"),
        "{wire}"
    );
    // Claude Code was asked in its stream-json mode, with no prompt.
    let args = std::fs::read_to_string(root.join("claude-args")).unwrap();
    assert_eq!(
        args.trim(),
        "-p --input-format stream-json --output-format stream-json --verbose"
    );

    // One Agent only, when named.
    asked.provider = Some(PROVIDER_CODEX.into());
    let one = answer(&asked, &[shared(true)], &claude, &codex, "host:windows");
    assert_eq!(one.models.as_ref().unwrap().len(), 1);

    // A refresh flag belongs to a model query only.
    let mut bad = query(RemoteSessionOperationV1::Discover);
    bad.refresh = Some(true);
    assert!(validate_query(&bad).is_err());
    let _ = std::fs::remove_dir_all(root);
}

/// A Source read from another device: only where its share lets Agents read
/// sessions, only that folder's sessions, never the folder's path, and
/// nothing once the share no longer lists it.
#[test]
fn an_agent_reads_a_session_there_only_while_its_share_says_so() {
    let root = std::env::temp_dir().join(format!("pastey-source-read-{}", Uuid::new_v4()));
    let workspace = root.join("work").join("web");
    std::fs::create_dir_all(&workspace).unwrap();
    let workspace = workspace.canonicalize().unwrap();
    let config = root.join("claude");
    let project = crate::native_agent::sessions::claude::project_dir_for_tests(&config, &workspace);
    std::fs::create_dir_all(&project).unwrap();
    let cwd = workspace.to_string_lossy().into_owned();
    let session = "0b5c3f1e-2a4d-4c6b-9e8f-1a2b3c4d5e6f";
    let lines = [
        serde_json::json!({"type": "user", "uuid": "u1", "cwd": cwd, "timestamp": "2026-12-01T10:00:00Z",
            "message": {"role": "user", "content": "Page OrdersTable by cursor"}}),
        serde_json::json!({"type": "assistant", "uuid": "a1", "timestamp": "2026-12-01T10:01:00Z",
        "message": {"role": "assistant", "content": [
            {"type": "text", "text": format!("Changed {cwd}/OrdersTable.js to send ?cursor=.")},
            {"type": "tool_use", "id": "t1", "name": "Edit", "input": {"file_path": format!("{cwd}/OrdersTable.js")}},
        ]}}),
    ];
    std::fs::write(
        project.join(format!("{session}.jsonl")),
        lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let claude = ClaudeSessionSourceV1::at(&config, None);
    let codex = CodexSessionSourceV1::new(PathBuf::from("/nonexistent/codex"), vec![]);
    let scope = |agent_reads: bool| crate::session_read_access::SessionReadScopeV1 {
        scope_ref: "scope:0123456789abcdef".into(),
        workspace: workspace.clone(),
        label: "web".into(),
        read_sessions: true,
        share_excerpts: false,
        agent_requests: false,
        agent_reads,
        expires_at: crate::storage::now_ts() + 3_600,
        full_access: false,
    };
    let mut asked = query(RemoteSessionOperationV1::Read);
    asked.provider = Some(PROVIDER_CLAUDE_CODE.into());
    asked.session_id = Some(session.into());
    asked.scope_ref = Some("scope:0123456789abcdef".into());
    asked.tool = Some("read".into());
    asked.arguments = Some(serde_json::from_value(serde_json::json!({"turn": 1})).unwrap());
    validate_query(&asked).unwrap();

    let read = answer(&asked, &[scope(true)], &claude, &codex, "host:windows");
    assert_eq!(read.outcome, RemoteSessionOutcomeV1::Ok);
    validate_response(&read).unwrap();
    let text = read.text.as_deref().unwrap();
    assert!(
        text.contains("Page OrdersTable by cursor") && text.contains("Changed ./OrdersTable.js"),
        "{text}"
    );
    assert!(
        !serde_json::to_string(&read).unwrap().contains(&cwd),
        "the folder's path stays on the Host"
    );

    // Sessions alone, a share that no longer lists the folder, another
    // folder's scope: nothing.
    for scopes in [vec![scope(false)], vec![]] {
        let refused = answer(&asked, &scopes, &claude, &codex, "host:windows");
        assert_eq!(refused.outcome, RemoteSessionOutcomeV1::NotAuthorized);
        assert!(refused.text.is_none());
    }
    let mut other = asked.clone();
    other.scope_ref = Some("scope:fedcba9876543210".into());
    assert_eq!(
        answer(&other, &[scope(true)], &claude, &codex, "host:windows").outcome,
        RemoteSessionOutcomeV1::NotAuthorized
    );
    // A session that is not in the shared folder is not found.
    let mut elsewhere = asked.clone();
    elsewhere.session_id = Some("1b5c3f1e-2a4d-4c6b-9e8f-1a2b3c4d5e6f".into());
    assert_eq!(
        answer(&elsewhere, &[scope(true)], &claude, &codex, "host:windows").outcome,
        RemoteSessionOutcomeV1::NotFound
    );

    // Only the four reading tools, and only with their arguments.
    let mut listing = asked.clone();
    listing.tool = Some("sources".into());
    assert!(validate_query(&listing).is_err());
    let mut bare = asked.clone();
    bare.arguments = None;
    assert!(validate_query(&bare).is_err());
    let mut stray = query(RemoteSessionOperationV1::Inspect);
    stray.tool = Some("read".into());
    assert!(validate_query(&stray).is_err());
    let _ = std::fs::remove_dir_all(root);
}

/// A relayed read names one tool and its task, nothing about where the
/// session is (the asked device's grant decides that), and is never
/// answered by the share-checked reader.
#[test]
fn a_relayed_read_names_only_a_tool_and_its_task() {
    let mut relayed = query(RemoteSessionOperationV1::Relay);
    relayed.tool = Some("outline".into());
    relayed.arguments = Some(serde_json::from_value(serde_json::json!({"source": "S1"})).unwrap());
    relayed.task_id = Some("native-agent:1".into());
    validate_query(&relayed).unwrap();
    // `sources` too: the asked device lists its own grant.
    let mut listing = relayed.clone();
    listing.tool = Some("sources".into());
    validate_query(&listing).unwrap();
    // On the wire, its call is `toolInput` (Room Control refuses `arguments`).
    let wire = serde_json::to_value(&relayed).unwrap();
    assert!(
        wire.get("arguments").is_none() && wire["toolInput"]["source"] == "S1",
        "{wire}"
    );
    for broken in [
        RemoteSessionQueryV1 {
            task_id: None,
            ..relayed.clone()
        },
        RemoteSessionQueryV1 {
            tool: Some("write".into()),
            ..relayed.clone()
        },
        RemoteSessionQueryV1 {
            arguments: None,
            ..relayed.clone()
        },
        RemoteSessionQueryV1 {
            scope_ref: Some("scope:0123456789abcdef".into()),
            ..relayed.clone()
        },
        RemoteSessionQueryV1 {
            session_id: Some("0b5c3f1e-2a4d-4c6b-9e8f-1a2b3c4d5e6f".into()),
            ..relayed.clone()
        },
        RemoteSessionQueryV1 {
            provider: Some(PROVIDER_CLAUDE_CODE.into()),
            ..relayed.clone()
        },
        RemoteSessionQueryV1 {
            task_id: Some("x\ny".into()),
            ..relayed.clone()
        },
    ] {
        assert!(validate_query(&broken).is_err(), "{broken:?}");
    }
    // A task id belongs only to a relay.
    let mut stray = query(RemoteSessionOperationV1::Discover);
    stray.task_id = Some("native-agent:1".into());
    assert!(validate_query(&stray).is_err());
    let claude = crate::native_agent::sessions::ClaudeSessionSourceV1::at(
        std::path::Path::new("/nonexistent"),
        None,
    );
    let codex = crate::native_agent::sessions::CodexSessionSourceV1::new(
        std::path::PathBuf::from("/nonexistent"),
        vec![],
    );
    let refused = answer(&relayed, &[], &claude, &codex, "host:mac");
    assert_eq!(refused.outcome, RemoteSessionOutcomeV1::NotAuthorized);
    let answered = relay_answer(&relayed, "host:mac", Some("1 turn(s).".into()));
    assert_eq!(
        (answered.outcome, answered.text.as_deref()),
        (RemoteSessionOutcomeV1::Ok, Some("1 turn(s)."))
    );
    validate_response(&answered).unwrap();
    assert_eq!(
        relay_answer(&relayed, "host:mac", None).outcome,
        RemoteSessionOutcomeV1::NotAuthorized
    );
}

/// Which session a task the asking device sent here runs in: the query
/// names only that task, and the answer only that session.
#[test]
fn a_task_session_query_names_only_its_task_and_is_answered_only_with_its_session() {
    let mut asked = query(RemoteSessionOperationV1::TaskSession);
    asked.task_id = Some("native-agent:1".into());
    validate_query(&asked).unwrap();
    for broken in [
        RemoteSessionQueryV1 {
            task_id: None,
            ..asked.clone()
        },
        RemoteSessionQueryV1 {
            tool: Some("outline".into()),
            ..asked.clone()
        },
        RemoteSessionQueryV1 {
            scope_ref: Some("scope:0123456789abcdef".into()),
            ..asked.clone()
        },
        RemoteSessionQueryV1 {
            session_id: Some("0b5c3f1e-2a4d-4c6b-9e8f-1a2b3c4d5e6f".into()),
            ..asked.clone()
        },
        RemoteSessionQueryV1 {
            provider: Some(PROVIDER_CLAUDE_CODE.into()),
            ..asked.clone()
        },
        RemoteSessionQueryV1 {
            text: Some("x".into()),
            ..asked.clone()
        },
    ] {
        assert!(validate_query(&broken).is_err(), "{broken:?}");
    }
    // Never answered by the share-checked reader.
    let claude = crate::native_agent::sessions::ClaudeSessionSourceV1::at(
        std::path::Path::new("/nonexistent"),
        None,
    );
    let codex = crate::native_agent::sessions::CodexSessionSourceV1::new(
        std::path::PathBuf::from("/nonexistent"),
        vec![],
    );
    assert_eq!(
        answer(&asked, &[], &claude, &codex, "host:mac").outcome,
        RemoteSessionOutcomeV1::NotAuthorized
    );
    let session = RemoteTaskSessionV1 {
        provider: PROVIDER_CLAUDE_CODE.into(),
        session_id: "0b5c3f1e-2a4d-4c6b-9e8f-1a2b3c4d5e6f".into(),
    };
    let answered = task_session_answer(&asked, "host:windows", Some(session.clone()));
    assert_eq!(answered.outcome, RemoteSessionOutcomeV1::Ok);
    validate_response(&answered).unwrap();
    let wire = serde_json::to_value(&answered).unwrap();
    assert_eq!(
        wire["taskSession"]["sessionId"], "0b5c3f1e-2a4d-4c6b-9e8f-1a2b3c4d5e6f",
        "{wire}"
    );
    assert_eq!(
        task_session_answer(&asked, "host:windows", None).outcome,
        RemoteSessionOutcomeV1::NotFound
    );
    // A session no discovery could name is refused on the way in.
    for wrong in [
        RemoteTaskSessionV1 {
            provider: "gemini".into(),
            ..session.clone()
        },
        RemoteTaskSessionV1 {
            session_id: "../x".into(),
            ..session.clone()
        },
        RemoteTaskSessionV1 {
            session_id: String::new(),
            ..session.clone()
        },
    ] {
        let mut answered = answered.clone();
        answered.task_session = Some(wrong);
        assert!(validate_response(&answered).is_err());
    }
    // Answers from before it carry none.
    assert!(wire.get("taskSession").is_some());
    let older = serde_json::to_value(task_session_answer(&asked, "host:windows", None)).unwrap();
    assert!(older.get("taskSession").is_none());
}
