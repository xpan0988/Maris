use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::*;
use crate::native_agent::sessions::{ClaudeSessionSourceV1, CodexSessionSourceV1};

struct FixtureV1 {
    root: PathBuf,
    config: PathBuf,
    workspace: PathBuf,
    paths: AppPaths,
}

const SESSION: &str = "0b5c3f1e-2a4d-4c6b-9e8f-1a2b3c4d5e6f";

impl FixtureV1 {
    fn new() -> Self {
        // Windows normally puts TEMP inside the forbidden LocalAppData tree.
        #[cfg(windows)]
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        #[cfg(not(windows))]
        let base = std::env::temp_dir();
        let root = base.join(format!("pastey-sources-{}", uuid::Uuid::new_v4()));
        let workspace = root.join("work").join("api");
        std::fs::create_dir_all(&workspace).unwrap();
        let workspace = workspace.canonicalize().unwrap();
        let config = root.join("claude");
        let paths = AppPaths::new(root.join("data"), root.join("logs"));
        std::fs::create_dir_all(&paths.app_data_dir).unwrap();
        storage::init_database(&paths).unwrap();
        Self {
            root,
            config,
            workspace,
            paths,
        }
    }

    fn claude(&self) -> ClaudeSessionSourceV1 {
        ClaudeSessionSourceV1::at(&self.config, None)
    }

    /// A Claude Code transcript of `turns` turns in the workspace.
    fn transcript(&self, turns: usize) {
        let dir = crate::native_agent::sessions::claude::project_dir_for_tests(
            &self.config,
            &self.workspace,
        );
        std::fs::create_dir_all(&dir).unwrap();
        let cwd = self.workspace.to_string_lossy().into_owned();
        let mut lines: Vec<Value> = Vec::new();
        for turn in 1..=turns {
            let at = format!("2026-12-0{}T10:0{}:00Z", 1 + turn % 8, turn % 10);
            lines.push(json!({"type": "user", "uuid": format!("u{turn}"), "cwd": cwd, "timestamp": at,
                "message": {"role": "user", "content": format!("Turn {turn}: switch /v2/orders to cursors")}}));
            lines.push(json!({"type": "assistant", "uuid": format!("a{turn}"), "timestamp": at,
                "message": {"role": "assistant", "model": "claude", "content": [
                    {"type": "text", "text": format!("Reply {turn}: moved {} to cursors.", cwd)},
                    {"type": "tool_use", "id": format!("t{turn}"), "name": "Edit", "input": {"file_path": self.workspace.join("orders.py")}},
                    {"type": "tool_use", "id": format!("b{turn}"), "name": "Bash", "input": {"command": "pytest -q"}},
                ]}}));
            // A sub-agent's side chain is not the session's own.
            lines.push(
                json!({"type": "assistant", "isSidechain": true, "timestamp": at,
                "message": {"content": [{"type": "text", "text": "SIDECHAIN"}]}}),
            );
        }
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        std::fs::write(dir.join(format!("{SESSION}.jsonl")), text).unwrap();
    }

    fn history(&self) -> SourceHistoryV1 {
        sessions::source_history(
            &self.claude(),
            &CodexSessionSourceV1::new(PathBuf::from("/nonexistent/codex"), Vec::new()),
            std::slice::from_ref(&self.workspace),
            PROVIDER_CLAUDE_CODE,
            SESSION,
        )
        .unwrap()
    }
}

impl Drop for FixtureV1 {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn args(value: Value) -> ToolArgsV1 {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_claude_code_transcript_reads_turn_by_turn_without_side_chains() {
    let fixture = FixtureV1::new();
    fixture.transcript(3);
    let history = fixture.history();
    assert!(history.complete);
    assert_eq!(history.turns.len(), 3);
    let turn = &history.turns[1];
    assert_eq!(turn.prompt, "Turn 2: switch /v2/orders to cursors");
    assert!(turn.reply.starts_with("Reply 2: moved"), "{}", turn.reply);
    assert_eq!(
        turn.tools,
        vec![
            format!("Edit: {}", fixture.workspace.join("orders.py").display()),
            "Bash: pytest -q".to_owned()
        ]
    );
    assert_eq!(
        turn.changed,
        vec!["orders.py"],
        "relative to the session's folder"
    );
    assert!(history
        .turns
        .iter()
        .all(|turn| !turn.reply.contains("SIDECHAIN")));
    // Another folder's session, or an id that is not one, is not found.
    let other = fixture.root.join("work");
    assert!(sessions::source_history(
        &fixture.claude(),
        &CodexSessionSourceV1::new(PathBuf::from("/nonexistent/codex"), Vec::new()),
        &[other.canonicalize().unwrap()],
        PROVIDER_CLAUDE_CODE,
        SESSION,
    )
    .is_err());
}

#[test]
fn the_tools_answer_what_the_agent_asks_and_no_more() {
    let fixture = FixtureV1::new();
    fixture.transcript(120);
    let history = fixture.history();
    let outline = run_tool(&history, "outline", &ToolArgsV1::default()).unwrap();
    assert!(outline.starts_with("120 turn(s)."), "{outline}");
    assert!(
        outline.contains("1. 2026-12-02 10:01 UTC · \"Turn 1: switch /v2/orders to cursors\""),
        "{outline}"
    );
    assert!(
        outline.contains("More: outline with from=101."),
        "pages of 100"
    );
    let page = run_tool(&history, "outline", &args(json!({"from": 101}))).unwrap();
    assert!(page.contains("\n101. ") && page.contains("\n120. ") && !page.contains("\n100. "));
    let read = run_tool(
        &history,
        "read",
        &args(json!({"turn": 7, "part": "prompt"})),
    )
    .unwrap();
    assert_eq!(read, "Turn 7: switch /v2/orders to cursors");
    let all = run_tool(&history, "read", &args(json!({"turn": 7}))).unwrap();
    assert!(
        all.contains("## Reply (the Agent's own account)"),
        "replies are claims, said so"
    );
    assert!(run_tool(&history, "read", &args(json!({"turn": 121})))
        .unwrap_err()
        .contains("the session has 120"));
    assert!(run_tool(&history, "read", &ToolArgsV1::default()).is_err());
    let search = run_tool(&history, "search", &args(json!({"query": "PYTEST"}))).unwrap();
    assert!(
        search.starts_with("20 match(es) (the first 20)"),
        "{search}"
    );
    assert!(run_tool(
        &history,
        "search",
        &args(json!({"query": "nothing like it"}))
    )
    .unwrap()
    .starts_with("No turn"));
    assert!(run_tool(&history, "search", &args(json!({"query": "x".repeat(201)}))).is_err());
    let changes = run_tool(&history, "changes", &args(json!({"turn": 3}))).unwrap();
    assert!(changes.starts_with("turn 3: orders.py"), "{changes}");
    assert!(changes.contains("shell commands may have changed others"));
    assert!(
        run_tool(&history, "edit", &ToolArgsV1::default()).is_err(),
        "read-only: no other tool"
    );
}

#[test]
fn a_long_part_is_read_in_pages() {
    let mut history = SourceHistoryV1 {
        workspace: PathBuf::from("/w"),
        ..SourceHistoryV1::default()
    };
    history.begin(None, "Explain");
    history.reply(None, &"é".repeat(40_000));
    let history = history.finish(true);
    let mut whole = String::new();
    let mut offset = 0;
    let mut pages = 0;
    loop {
        let page = run_tool(
            &history,
            "read",
            &args(json!({"turn": 1, "part": "reply", "offset": offset})),
        )
        .unwrap();
        assert!(page.len() <= MAX_ANSWER_BYTES);
        pages += 1;
        match page.split_once("\n\n[") {
            Some((text, more)) => {
                whole.push_str(text);
                offset = more
                    .rsplit("offset=")
                    .next()
                    .unwrap()
                    .trim_end_matches(']')
                    .parse()
                    .unwrap();
            }
            None => {
                whole.push_str(&page);
                break;
            }
        }
    }
    assert_eq!(pages, 3);
    assert_eq!(
        whole,
        "é".repeat(40_000),
        "pages join to the whole, cut only between characters"
    );
}

#[test]
fn an_answer_leaving_the_device_names_its_folder_and_home_by_dot_and_tilde() {
    let workspace = PathBuf::from("/Users/someone/work/api");
    let text = "Edit: /Users/someone/work/api/orders.py and /Users/someone/work/api";
    assert_eq!(redact_folder(text, &workspace), "Edit: ./orders.py and .");
}

#[test]
fn the_pointer_note_names_sources_and_how_to_read_them_and_summarises_nothing() {
    let sources = vec![
        SourceV1 {
            id: "S1".into(),
            provider: PROVIDER_CLAUDE_CODE.into(),
            session_id: SESSION.into(),
            title: "Cursor pagination".into(),
            location: SourceLocationV1::Local {
                folder: "/Users/someone/work/api".into(),
            },
            attached_at: 0,
        },
        SourceV1 {
            id: "S2".into(),
            provider: PROVIDER_CODEX.into(),
            session_id: "thread-1".into(),
            title: String::new(),
            location: SourceLocationV1::Remote {
                room_id: "room".into(),
                host_ref: "host:pc".into(),
                device_label: "Windows PC".into(),
                scope_ref: "scope:0123456789abcdef".into(),
                folder_label: "web".into(),
            },
            attached_at: 0,
        },
    ];
    let facts = HashMap::from([(
        "S1".to_owned(),
        "3 prompt(s), last turn 2026-12-01 10:01 UTC (completed), nothing has it open".to_owned(),
    )]);
    let note = pointer_note(&sources, &facts, &NoteViewV1::default());
    assert!(note.len() < 1024, "{}", note.len());
    assert!(note.contains(
        "- S1: Claude Code session \"Cursor pagination\", folder \"api\" on this device. 3 prompt(s), last turn 2026-12-01 10:01 UTC (completed), nothing has it open."
    ));
    assert!(note.contains("- S2: Codex session, folder \"web\" on Windows PC.\n"));
    assert!(note.contains(r#"mcp__maris__outline({"source":"S1"})"#));
    assert!(note.contains(r#"mcp__maris__read({"source":"S1","turn":1})"#));
    assert!(note.contains("read-only") && note.contains("not verified facts"));
    assert!(
        note.contains("\"$MARIS\" --maris-read outline S1"),
        "the shell form: {note}"
    );
    assert!(!note.contains("/Users/someone"), "no paths");
    // The same sources, read by an Agent on Windows: this device is named,
    // and a session on Windows is on that Agent's own device.
    let remaining = pointer_note(&sources[1..], &facts, &NoteViewV1::default());
    assert!(remaining.contains(r#"mcp__maris__outline({"source":"S2"})"#));
    assert!(!remaining.contains("S1"));
    let windows = pointer_note(
        &sources,
        &facts,
        &NoteViewV1 {
            provider: PROVIDER_CODEX,
            reader_host_ref: Some("host:pc"),
            this_device: "Studio Mac",
        },
    );
    assert!(!note.contains("ALL_TOOLS"));
    assert!(windows.contains("ALL_TOOLS"));
    assert!(
        windows.contains(
            "- S1: Claude Code session \"Cursor pagination\", folder \"api\" on Studio Mac."
        ),
        "{windows}"
    );
    assert!(
        windows.contains("- S2: Codex session, folder \"web\" on this device."),
        "{windows}"
    );
}

#[test]
fn a_shell_call_names_the_same_tool_and_arguments() {
    let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(
        cli_call(&words("sources")).unwrap(),
        ("sources".to_owned(), json!({}))
    );
    assert_eq!(
        cli_call(&words("outline S2 from=101")).unwrap(),
        ("outline".to_owned(), json!({"source": "S2", "from": 101}))
    );
    assert_eq!(
        cli_call(&["search".into(), "S1".into(), "query=retry = 3 times".into()]).unwrap(),
        (
            "search".to_owned(),
            json!({"source": "S1", "query": "retry = 3 times"})
        )
    );
    assert_eq!(
        cli_call(&words("read source=S1 turn=4 part=reply offset=0"))
            .unwrap()
            .1,
        json!({"source": "S1", "turn": 4, "part": "reply", "offset": 0})
    );
    for wrong in [
        "",
        "write S1",
        "read S1 S2",
        "read S1 turn=four",
        "read S1 turn=1 turn=2",
        "read S1 path=/etc",
    ] {
        assert!(cli_call(&words(wrong)).is_err(), "{wrong}");
    }
}

#[test]
fn grants_are_per_conversation_bounded_durable_and_detached_at_once() {
    let fixture = FixtureV1::new();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    let key = conversation_key("c-1").unwrap();
    let local = |session: &str| SourceInputV1 {
        provider: PROVIDER_CLAUDE_CODE.into(),
        session_id: session.into(),
        title: "Title\nwith a line".into(),
        location: SourceLocationV1::Local {
            folder: fixture.workspace.to_string_lossy().into_owned(),
        },
    };
    // Only a folder this user may name.
    let mut outside = local(SESSION);
    outside.location = SourceLocationV1::Local { folder: "/".into() };
    assert!(sources.attach(&fixture.paths, &key, outside).is_err());
    assert!(sources
        .attach(
            &fixture.paths,
            &key,
            SourceInputV1 {
                session_id: "../x".into(),
                ..local(SESSION)
            }
        )
        .is_err());
    let attached = sources
        .attach(&fixture.paths, &key, local(SESSION))
        .unwrap();
    assert_eq!(attached.len(), 1);
    assert_eq!(attached[0].id, "S1");
    assert_eq!(attached[0].title, "Title with a line");
    assert_eq!(
        sources
            .attach(&fixture.paths, &key, local(SESSION))
            .unwrap()
            .len(),
        1,
        "once"
    );
    for n in 1..MAX_SOURCES {
        sources
            .attach(
                &fixture.paths,
                &key,
                local(&format!("{n:08}-0000-0000-0000-000000000000")),
            )
            .unwrap();
    }
    assert!(sources
        .attach(
            &fixture.paths,
            &key,
            local("ffffffff-0000-0000-0000-000000000000")
        )
        .is_err());
    // Another conversation has none of them.
    assert!(sources.list(&conversation_key("c-2").unwrap()).is_empty());
    // Kept across a restart.
    let again = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    assert_eq!(again.list(&key).len(), MAX_SOURCES);
    // A running turn's token reads while the source is attached, not after.
    again.tokens.lock().insert(
        "token".into(),
        TokenUseV1::Conversation {
            key: key.clone(),
            task: Some("task-1".into()),
        },
    );
    assert_eq!(
        again.token_use("token"),
        Some(TokenUseV1::Conversation {
            key: key.clone(),
            task: Some("task-1".into())
        })
    );
    again.detach(&key, Some("S1")).unwrap();
    assert!(again.list(&key).iter().all(|source| source.id != "S1"));
    again.detach(&key, None).unwrap();
    assert!(again.list(&key).is_empty());
    assert!(SourcesV1::with_paths(fixture.paths.clone())
        .unwrap()
        .list(&key)
        .is_empty());
    // The token ends with its task.
    again.task_ended("task-1");
    assert!(again.token_use("token").is_none());
}

#[test]
fn a_relayed_turns_token_and_record_end_with_their_task_and_device() {
    let fixture = FixtureV1::new();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    // On the device asked to run: a token for exactly one task.
    let relay = TokenUseV1::Relay {
        room_id: "room".into(),
        requester: "host:mac".into(),
        task_id: "task-9".into(),
    };
    sources.tokens.lock().insert("relay".into(), relay.clone());
    sources.task_ended("task-1");
    assert_eq!(sources.token_use("relay"), Some(relay));
    sources.task_ended("task-9");
    assert!(sources.token_use("relay").is_none());
    // On the device that asked: reads come back only from where it sent
    // the task, and only to that conversation's grant.
    let key = conversation_key("remote-1").unwrap();
    assert_eq!(key, "conv:remote-1");
    let turn = RemoteTurnSourcesV1 {
        key: key.clone(),
        note: None,
        digest: String::new(),
    };
    sources.remote_started(&key, Some(&turn), "task-9", "room", "host:pc");
    // Asked which session it is once, not again.
    assert!(sources.should_ask_session("task-9"));
    assert!(!sources.should_ask_session("task-9"));
    assert!(
        !sources.should_ask_session("task-8"),
        "not a turn sent from here"
    );
    assert_eq!(
        sources.remote_run("task-9", "room", "host:pc").as_deref(),
        Some(key.as_str())
    );
    assert!(sources.remote_run("task-9", "room", "host:other").is_none());
    assert!(sources
        .remote_run("task-9", "other-room", "host:pc")
        .is_none());
    assert!(sources.remote_run("task-8", "room", "host:pc").is_none());
    // Forgetting that device ends it.
    sources.forget_remote("room", Some("host:pc")).unwrap();
    assert!(sources.remote_run("task-9", "room", "host:pc").is_none());
}

#[test]
fn continue_with_records_lineage_for_both_sessions_durably_and_bounded() {
    let fixture = FixtureV1::new();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    let folder = fixture.workspace.to_string_lossy().into_owned();
    let source = SourceInputV1 {
        provider: PROVIDER_CODEX.into(),
        session_id: "thread-1".into(),
        title: "Add cron parser".into(),
        location: SourceLocationV1::Local {
            folder: folder.clone(),
        },
    };
    let here = conversation_key("here").unwrap();
    assert!(
        sources
            .continue_with(&fixture.paths, &here, source.clone(), "gemini", "x")
            .is_err(),
        "a known Agent"
    );
    let attached = sources
        .continue_with(
            &fixture.paths,
            &here,
            source.clone(),
            PROVIDER_CLAUDE_CODE,
            "folder \"api\" on this device",
        )
        .unwrap();
    assert_eq!(attached[0].id, "S1", "the source is attached too");
    // The conversation's first turn names its session.
    sources
        .bind_turn(
            &here,
            PROVIDER_CLAUDE_CODE,
            &ConversationPlaceV1::Local {
                folder: folder.clone(),
            },
            true,
        )
        .unwrap();
    assert!(
        sources
            .continue_with(
                &fixture.paths,
                &here,
                source.clone(),
                PROVIDER_CLAUDE_CODE,
                "again"
            )
            .is_err(),
        "a conversation that ran"
    );
    sources.name_session(&here, SESSION, None);
    sources.name_session(&here, "another-session", None);
    // A conversation on another device continues the same session, and
    // that device names its exact session (`TaskSession`).
    let there = conversation_key("there").unwrap();
    sources
        .continue_with(
            &fixture.paths,
            &there,
            source.clone(),
            PROVIDER_CODEX,
            "folder \"web\" on Windows PC",
        )
        .unwrap();
    let remote_place = ConversationPlaceV1::Remote {
        room_id: "room".into(),
        host_ref: "host:pc".into(),
        workspace: "scope:0123456789abcdef".into(),
    };
    sources
        .bind_turn(&there, PROVIDER_CODEX, &remote_place, true)
        .unwrap();
    sources.remote_started(&there, None, "task-r", "room", "host:pc");
    sources.remote_session("task-r", "room", "host:other", "thread-elsewhere");
    sources.remote_session("task-r", "room", "host:pc", "thread-r");

    let again = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    let of_source = again.session_lineage(PROVIDER_CODEX, "thread-1", None);
    assert!(of_source.continues.is_empty());
    let places: Vec<&str> = of_source
        .continued_in
        .iter()
        .map(|entry| entry.place.as_str())
        .collect();
    assert_eq!(
        places,
        [
            "folder \"api\" on this device",
            "folder \"web\" on Windows PC"
        ]
    );
    let of_new = again.session_lineage(PROVIDER_CLAUDE_CODE, SESSION, None);
    assert_eq!(of_new.continues.len(), 1, "named once, by the first turn");
    assert_eq!(of_new.continues[0].source.title, "Add cron parser");
    assert!(again
        .session_lineage(PROVIDER_CLAUDE_CODE, "another-session", None)
        .continues
        .is_empty());
    // The remote conversation's own session, on that device only.
    let of_remote = again.session_lineage(PROVIDER_CODEX, "thread-r", Some("host:pc"));
    assert_eq!(of_remote.continues.len(), 1);
    assert_eq!(
        of_remote.continues[0].session_host.as_deref(),
        Some("host:pc")
    );
    assert!(
        again
            .session_lineage(PROVIDER_CODEX, "thread-r", None)
            .continues
            .is_empty(),
        "not a session of this device"
    );
    assert!(
        again
            .session_lineage(PROVIDER_CODEX, "thread-elsewhere", Some("host:other"))
            .continues
            .is_empty(),
        "only the device it was sent to"
    );
    assert!(again.session_matches(&there, "thread-r", Some("host:pc")));
    assert!(!again.session_matches(&there, "thread-other", Some("host:pc")));
    assert!(!again.session_matches(&there, "thread-r", None));
    assert_eq!(
        again.conversation_lineage(&there).unwrap().place,
        "folder \"web\" on Windows PC"
    );
    // What the renderer gets carries no conversation key.
    let shown = serde_json::to_value(&of_source).unwrap();
    assert!(shown["continuedIn"][0].get("conversation").is_none());

    // A Bridge that ends takes its conversations' lineage with it.
    again.forget_remote("room", None).unwrap();
    assert!(again.conversation_lineage(&there).is_none());
    assert!(again.list(&there).is_empty());
    assert_eq!(
        SourcesV1::with_paths(fixture.paths.clone())
            .unwrap()
            .session_lineage(PROVIDER_CODEX, "thread-1", None)
            .continued_in
            .len(),
        1
    );

    // At most MAX_LINEAGE are kept, the oldest going first.
    for n in 0..MAX_LINEAGE {
        let key = conversation_key(&format!("n{n}")).unwrap();
        again
            .continue_with(
                &fixture.paths,
                &key,
                source.clone(),
                PROVIDER_CODEX,
                &format!("place {n}"),
            )
            .unwrap();
    }
    let kept = SourcesV1::with_paths(fixture.paths.clone())
        .unwrap()
        .session_lineage(PROVIDER_CODEX, "thread-1", None)
        .continued_in;
    assert_eq!(kept.len(), MAX_LINEAGE);
    assert_eq!(kept[0].place, "place 0");
}

#[test]
fn the_tools_give_an_agents_shell_the_same_calls() {
    let tools = SourceToolsV1 {
        program: PathBuf::from("/Applications/Maris.app/Contents/MacOS/Maris"),
        config: PathBuf::from("/data/source-tools/abc.json"),
        claude_config: PathBuf::from("/data/source-tools/abc.mcp.json"),
    };
    let env = tools.env();
    assert_eq!(
        env[0],
        (
            "MARIS",
            "/Applications/Maris.app/Contents/MacOS/Maris".into()
        )
    );
    assert_eq!(
        env[1],
        ("MARIS_SOURCES", "/data/source-tools/abc.json".into())
    );
}

#[test]
fn a_bridge_that_ends_takes_its_remote_sources_with_it() {
    let fixture = FixtureV1::new();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    let key = conversation_key("here").unwrap();
    let remote = |host: &str| SourceInputV1 {
        provider: PROVIDER_CODEX.into(),
        session_id: format!("thread-{}", host.trim_start_matches("host:")),
        title: String::new(),
        location: SourceLocationV1::Remote {
            room_id: "room".into(),
            host_ref: host.into(),
            device_label: "PC".into(),
            scope_ref: "scope:0123456789abcdef".into(),
            folder_label: "web".into(),
        },
    };
    sources
        .attach(&fixture.paths, &key, remote("host:a"))
        .unwrap();
    sources
        .attach(&fixture.paths, &key, remote("host:b"))
        .unwrap();
    sources.forget_remote("room", Some("host:a")).unwrap();
    assert_eq!(sources.list(&key).len(), 1);
    sources.forget_remote("other-room", None).unwrap();
    assert_eq!(sources.list(&key).len(), 1);
    sources.forget_remote("room", None).unwrap();
    assert!(sources.list(&key).is_empty());
    // A conversation on a device of that Bridge goes with it.
    let there = conversation_key("there").unwrap();
    let elsewhere = conversation_key("elsewhere").unwrap();
    let on = |room: &str| ConversationPlaceV1::Remote {
        room_id: room.into(),
        host_ref: "host:a".into(),
        workspace: "scope:0123456789abcdef".into(),
    };
    let local = SourceInputV1 {
        provider: PROVIDER_CODEX.into(),
        session_id: "thread-1".into(),
        title: String::new(),
        location: SourceLocationV1::Local {
            folder: fixture.workspace.to_string_lossy().into_owned(),
        },
    };
    sources
        .attach(&fixture.paths, &there, local.clone())
        .unwrap();
    sources.attach(&fixture.paths, &elsewhere, local).unwrap();
    sources
        .bind_turn(&there, PROVIDER_CODEX, &on("room"), true)
        .unwrap();
    sources
        .bind_turn(&elsewhere, PROVIDER_CODEX, &on("room-2"), true)
        .unwrap();
    sources.forget_remote("room", Some("host:b")).unwrap();
    assert_eq!(sources.list(&there).len(), 1);
    sources.forget_remote("room", Some("host:a")).unwrap();
    assert!(sources.list(&there).is_empty());
    assert_eq!(sources.list(&elsewhere).len(), 1);
}

#[test]
fn the_server_speaks_mcp_lists_five_read_only_tools_and_passes_calls_on() {
    let input = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "outline", "arguments": {"source": "S1"}}}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "read", "arguments": {}}}),
        json!({"jsonrpc": "2.0", "id": 5, "method": "resources/list"}),
    ]
    .iter()
    .map(|line| format!("{line}\n"))
    .collect::<String>();
    let mut output = Vec::new();
    let calls = std::cell::RefCell::new(Vec::new());
    serve(input.as_bytes(), &mut output, &|tool, arguments| {
        calls
            .borrow_mut()
            .push((tool.to_owned(), arguments.clone()));
        if tool == "outline" {
            Ok("3 turn(s).".into())
        } else {
            Err("Name a `turn`.".into())
        }
    });
    let answers: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(answers.len(), 5, "a notification gets no answer");
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOLS);
    let upfront: Vec<_> = tools
        .iter()
        .filter(|tool| tool["_meta"]["anthropic/alwaysLoad"] == true)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(upfront, ["outline", "read"]);
    assert!(tools
        .iter()
        .all(|tool| tool["annotations"]["readOnlyHint"] == true
            && tool["annotations"]["destructiveHint"] == false));
    assert_eq!(answers[2]["result"]["content"][0]["text"], "3 turn(s).");
    assert_eq!(answers[3]["result"]["isError"], true);
    assert_eq!(answers[4]["error"]["code"], -32601);
    assert_eq!(
        calls.borrow()[0],
        ("outline".to_owned(), json!({"source": "S1"}))
    );
}

#[test]
fn the_tools_are_bound_to_each_harness_for_this_process_only() {
    let tools = SourceToolsV1 {
        program: PathBuf::from("/Applications/Maris.app/Contents/MacOS/Maris"),
        config: PathBuf::from("/data/source-tools/abc.json"),
        claude_config: PathBuf::from("/data/source-tools/abc.mcp.json"),
    };
    let claude: Value = serde_json::from_str(&tools.claude_config_json()).unwrap();
    assert_eq!(
        claude["mcpServers"]["maris"]["args"],
        json!(["--maris-sources", "/data/source-tools/abc.json"])
    );
    assert_eq!(
        SourceToolsV1::claude_allowed_tools(),
        "mcp__maris__sources,mcp__maris__outline,mcp__maris__read,mcp__maris__search,mcp__maris__changes"
    );
    let codex = tools.codex_overrides();
    assert!(
        codex.contains(&r#"mcp_servers.maris.default_tools_approval_mode="approve""#.to_owned())
    );
}

#[test]
fn a_grant_belongs_to_one_conversation_its_agent_place_and_session() {
    let fixture = FixtureV1::new();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    let folder = fixture.workspace.to_string_lossy().into_owned();
    let here = ConversationPlaceV1::Local {
        folder: folder.clone(),
    };
    let input = SourceInputV1 {
        provider: PROVIDER_CLAUDE_CODE.into(),
        session_id: SESSION.into(),
        title: String::new(),
        location: SourceLocationV1::Local {
            folder: folder.clone(),
        },
    };
    for wrong in ["", " ", "a/b", "a b", "x\ny", &"x".repeat(201)] {
        assert!(conversation_key(wrong).is_err(), "{wrong:?}");
    }
    let first = conversation_key("first").unwrap();
    let second = conversation_key("second").unwrap();
    sources.attach(&fixture.paths, &first, input).unwrap();
    // Another conversation of the same Agent in the same folder inherits
    // nothing.
    sources
        .bind_turn(&second, PROVIDER_CODEX, &here, true)
        .unwrap();
    assert!(sources.list(&second).is_empty());
    // Bound by its first turn: another Agent or place is refused.
    sources
        .bind_turn(&first, PROVIDER_CODEX, &here, true)
        .unwrap();
    assert!(
        sources
            .bind_turn(&first, PROVIDER_CLAUDE_CODE, &here, false)
            .is_err(),
        "another Agent"
    );
    let moved = ConversationPlaceV1::Moved {
        room_id: "room".into(),
        host_ref: "host:pc".into(),
        folder: folder.clone(),
    };
    assert!(
        sources
            .bind_turn(&first, PROVIDER_CODEX, &moved, false)
            .is_err(),
        "another place"
    );
    let elsewhere = ConversationPlaceV1::Local {
        folder: "/elsewhere".into(),
    };
    assert!(
        sources
            .bind_turn(&first, PROVIDER_CODEX, &elsewhere, false)
            .is_err(),
        "another folder"
    );
    sources
        .bind_turn(&first, PROVIDER_CODEX, &here, false)
        .unwrap();
    // Then to its session: a new conversation reusing it is refused, and a
    // run in another session reads nothing.
    sources.name_session(&first, "thread-1", None);
    sources.name_session(&first, "thread-2", None);
    assert!(
        sources
            .bind_turn(&first, PROVIDER_CODEX, &here, true)
            .is_err(),
        "a new conversation"
    );
    sources
        .bind_turn(&first, PROVIDER_CODEX, &here, false)
        .unwrap();
    assert!(sources.session_matches(&first, "thread-1", None));
    assert!(!sources.session_matches(&first, "thread-2", None));
    assert!(!sources.session_matches(&first, "thread-1", Some("host:pc")));
    // A session reported from a device does not bind a local conversation.
    sources.name_session(&second, "thread-9", Some(("room", "host:pc")));
    assert!(
        sources.session_matches(&second, "anything", None),
        "nothing to bind: no sources"
    );
    // Detaching everything and attaching again keeps it that conversation's.
    sources.detach(&first, None).unwrap();
    assert!(sources.list(&first).is_empty());
    let input = SourceInputV1 {
        provider: PROVIDER_CLAUDE_CODE.into(),
        session_id: SESSION.into(),
        title: String::new(),
        location: SourceLocationV1::Local {
            folder: folder.clone(),
        },
    };
    sources.attach(&fixture.paths, &first, input).unwrap();
    assert!(!sources.session_matches(&first, "thread-2", None));
    // The binding is kept across a restart.
    let again = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    assert!(again.session_matches(&first, "thread-1", None));
    assert!(!again.session_matches(&first, "thread-2", None));
    assert!(again
        .bind_turn(&first, PROVIDER_CLAUDE_CODE, &here, false)
        .is_err());
}

#[test]
fn a_grant_keyed_by_agent_and_folder_is_dropped_not_inherited() {
    let fixture = FixtureV1::new();
    let old = json!({"sources": [{"id": "S1", "provider": "codex", "sessionId": "thread-1", "title": "", "location": {"kind": "local", "folder": "/work"}, "attachedAt": 1}]});
    storage::save_source_grant(&fixture.paths, "codex:/work/api", Some(&old.to_string())).unwrap();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    assert!(sources.grants.lock().is_empty());
    assert!(
        storage::load_source_grants(&fixture.paths)
            .unwrap()
            .is_empty(),
        "deleted, not kept"
    );
}

#[test]
fn drafts_that_never_ran_are_evicted_before_conversations_that_did() {
    let fixture = FixtureV1::new();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    let folder = fixture.workspace.to_string_lossy().into_owned();
    let input = SourceInputV1 {
        provider: PROVIDER_CLAUDE_CODE.into(),
        session_id: SESSION.into(),
        title: String::new(),
        location: SourceLocationV1::Local {
            folder: folder.clone(),
        },
    };
    let ran = conversation_key("ran").unwrap();
    sources.attach(&fixture.paths, &ran, input.clone()).unwrap();
    sources
        .bind_turn(
            &ran,
            PROVIDER_CODEX,
            &ConversationPlaceV1::Local { folder },
            true,
        )
        .unwrap();
    for n in 1..MAX_CONVERSATIONS {
        sources
            .attach(
                &fixture.paths,
                &conversation_key(&format!("draft-{n}")).unwrap(),
                input.clone(),
            )
            .unwrap();
    }
    sources
        .attach(
            &fixture.paths,
            &conversation_key("one-more").unwrap(),
            input,
        )
        .unwrap();
    assert_eq!(sources.grants.lock().len(), MAX_CONVERSATIONS);
    assert_eq!(
        sources.list(&ran).len(),
        1,
        "the conversation that ran is kept"
    );
    assert_eq!(
        storage::load_source_grants(&fixture.paths).unwrap().len(),
        MAX_CONVERSATIONS
    );
}

#[test]
fn outlines_expose_multiline_corrections_and_page_by_utf8_bytes_without_skips() {
    let fixture = FixtureV1::new();
    fixture.transcript(120);
    let mut history = fixture.history();
    for turn in &mut history.turns {
        turn.prompt = "新".repeat(1000);
        turn.reply = "🦉".repeat(500);
    }
    let mut from = 1;
    while from <= 120 {
        let page = run_tool(&history, "outline", &args(json!({"from": from}))).unwrap();
        assert!(page.len() <= MAX_ANSWER_BYTES);
        let mut rows = page
            .lines()
            .skip(1)
            .filter(|line| !line.starts_with("More:"))
            .peekable();
        assert!(rows.peek().is_some());
        for row in rows {
            assert!(row.starts_with(&format!("{from}. ")) && row.contains('…'));
            from += 1;
        }
        if from <= 120 {
            assert!(page.ends_with(&format!("More: outline with from={from}.\n")));
        }
    }
    assert_eq!(from, 121);
    history.turns.truncate(2);
    history.turns[0].prompt = format!("Old rule\n{}\nCorrection: use 40", "x".repeat(250));
    let page = run_tool(&history, "outline", &ToolArgsV1::default()).unwrap();
    assert!(page.contains(" Correction: use 40"));
    assert_eq!(page.lines().count(), 3);
    assert!(run_tool(&history, "outline", &args(json!({"from": usize::MAX}))).is_ok());
}

#[test]
fn outlines_keep_corrections_between_repeated_rows_without_changing_reads() {
    let fixture = FixtureV1::new();
    fixture.transcript(1);
    let mut history = fixture.history();
    let rows = |n| {
        (0..n)
            .map(|i| format!("line {i} input={} time={}s\n", i * 20, i + 1))
            .collect::<String>()
    };
    let prompt = format!(
        "Original limit 80\n{}Final limit 49\n{}最后一个条件 🦉",
        rows(37),
        rows(203)
    );
    history.turns[0].prompt = prompt.clone();
    let page = run_tool(&history, "outline", &ToolArgsV1::default()).unwrap();
    for excerpt in [
        "Original limit 80",
        "36 rows omitted",
        "Final limit 49",
        "202 rows omitted",
        "最后一个条件 🦉",
    ] {
        assert!(page.contains(excerpt), "{page}");
    }
    let raw = run_tool(
        &history,
        "read",
        &args(json!({"turn": 1, "part": "prompt"})),
    )
    .unwrap();
    assert_eq!(raw, prompt);
    let prose = format!(
        "start {}middle{} tail",
        "中".repeat(1500),
        "🦉".repeat(1500)
    );
    let excerpt = prompt_preview(&prose, OUTLINE_TEXT);
    assert!(
        excerpt.starts_with("start") && excerpt.contains("middle") && excerpt.ends_with("tail")
    );
    assert_eq!(excerpt.matches("[…]").count(), 2);
    assert!(excerpt.chars().count() <= OUTLINE_TEXT);
    assert!(
        !prompt_preview(&format!("{}{}", rows(7), prose), OUTLINE_TEXT).contains("rows omitted")
    );
}

#[test]
fn search_finds_omitted_prompt_text_after_unicode_case_expansion() {
    let fixture = FixtureV1::new();
    fixture.transcript(1);
    let mut history = fixture.history();
    let prompt = format!(
        "{}{}最终条件{}",
        "İ".repeat(300),
        "中".repeat(101),
        "🦉".repeat(1600)
    );
    assert!(!prompt_preview(&prompt, 768).contains("最终条件"));
    history.turns[0].prompt = prompt;
    let hits = run_tool(&history, "search", &args(json!({"query": "最终条件"}))).unwrap();
    assert!(hits.contains("最终条件"), "{hits}");
}

#[test]
fn six_handoff_directions_keep_source_identity_and_revocation_separate() {
    let fixture = FixtureV1::new();
    let sources = SourcesV1::with_paths(fixture.paths.clone()).unwrap();
    let folder = fixture.workspace.to_string_lossy().into_owned();
    let here = ConversationPlaceV1::Local {
        folder: folder.clone(),
    };
    let providers = [PROVIDER_CODEX, sessions::PROVIDER_DSH, PROVIDER_CLAUDE_CODE];
    let mut checked = 0;
    for from in providers {
        for to in providers.into_iter().filter(|p| *p != from) {
            let key = conversation_key(&format!("{from}-{to}")).unwrap();
            let source = SourceInputV1 {
                provider: from.into(),
                session_id: SESSION.into(),
                title: "Fixture".into(),
                location: SourceLocationV1::Local {
                    folder: folder.clone(),
                },
            };
            let attached = sources
                .continue_with(&fixture.paths, &key, source, to, "here")
                .unwrap();
            sources.bind_turn(&key, to, &here, true).unwrap();
            let note = pointer_note(
                &attached,
                &HashMap::new(),
                &NoteViewV1 {
                    provider: to,
                    ..Default::default()
                },
            );
            assert!(
                note.contains("S1") && note.contains("mcp__maris__read") && !note.contains(SESSION)
            );
            assert!(sources.bind_turn(&key, from, &here, false).is_err());
            let dest = format!("dest-{checked}");
            sources.name_session(&key, &dest, None);
            let line = sources.session_lineage(to, &dest, None);
            assert_eq!(line.continues[0].source.provider, from);
            assert_eq!(line.continues[0].source.session_id, SESSION);
            sources.detach(&key, None).unwrap();
            assert!(sources.list(&key).is_empty());
            assert!(sources.conversation_lineage(&key).is_some());
            checked += 1;
        }
    }
    assert_eq!(checked, 6);
}
