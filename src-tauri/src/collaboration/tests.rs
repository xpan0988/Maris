use std::{fs, path::PathBuf};

use super::*;
use crate::native_agent::NativeActivityV1;

struct FixtureV1 {
    root: PathBuf,
    api: PathBuf,
    web: PathBuf,
}

impl FixtureV1 {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("pastey-collab-{name}-{}", Uuid::new_v4()));
        let api = root.join("api");
        let web = root.join("web");
        fs::create_dir_all(&api).unwrap();
        fs::create_dir_all(&web).unwrap();
        Self {
            api: api.canonicalize().unwrap(),
            web: web.canonicalize().unwrap(),
            root,
        }
    }

    fn members(&self) -> Vec<MemberInputV1> {
        vec![
            MemberInputV1 {
                options: Default::default(),
                alias: "api".into(),
                provider: ProviderV1::Codex,
                workspace: self.api.to_string_lossy().into(),
                role: "owns api/".into(),
            },
            MemberInputV1 {
                options: Default::default(),
                alias: "web".into(),
                provider: ProviderV1::ClaudeCode,
                workspace: self.web.to_string_lossy().into(),
                role: "owns web/".into(),
            },
        ]
    }

    fn paths(&self) -> AppPaths {
        let paths = AppPaths::new(self.root.join("app-data"), self.root.join("logs"));
        paths.ensure_directories().unwrap();
        storage::init_database(&paths).unwrap();
        paths
    }
}

impl Drop for FixtureV1 {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const TO_WEB: &str = "Found it.\n\n```pastey-message to=web\nsubject: Orders API now uses cursors\n\nOrdersTable still sends offset.\n```\n\n```pastey-summary\ndone: reviewed pagination\nopen: web still uses offset\n```\n";

fn ended(task_id: &str, provider: ProviderV1, workspace: &Path, text: Option<&str>) -> TurnEndedV1 {
    TurnEndedV1 {
        task_id: task_id.into(),
        capability_id: provider.capability().into(),
        workspace: Some(workspace.to_path_buf()),
        state: NativeAgentTaskStateV1::Completed,
        code: None,
        output: text.map(OpaqueCapabilityPayloadV1::text_for_tests),
        activity: None,
    }
}

fn free(_: &Path) -> bool {
    false
}

fn idle(_: &Path) -> MemberRuntimeV1 {
    MemberRuntimeV1::default()
}

fn service_with(fixture: &FixtureV1) -> (CollaborationServiceV1, String) {
    let mut service = CollaborationServiceV1::new(None).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    (service, id)
}

fn entries(service: &CollaborationServiceV1, id: &str) -> Vec<EntryV1> {
    service.view(id, idle).unwrap().entries
}

#[test]
fn a_collaboration_needs_distinct_valid_members() {
    let fixture = FixtureV1::new("create");
    let mut service = CollaborationServiceV1::new(None).unwrap();
    assert!(service.create_released("x", "", Vec::new()).is_err());
    let mut same_alias = fixture.members();
    same_alias[1].alias = "api".into();
    assert!(service.create_released("x", "", same_alias).is_err());
    let mut user_alias = fixture.members();
    user_alias[0].alias = USER_ALIAS.into();
    assert!(service.create_released("x", "", user_alias).is_err());
    let mut bad_alias = fixture.members();
    bad_alias[0].alias = "Web Team".into();
    assert!(service.create_released("x", "", bad_alias).is_err());
    let mut same_conversation = fixture.members();
    same_conversation[1].provider = ProviderV1::Codex;
    same_conversation[1].workspace = fixture.api.to_string_lossy().into();
    assert!(service.create_released("x", "", same_conversation).is_err());
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    // A conversation belongs to one collaboration at a time.
    assert!(service.create_released("again", "", fixture.members()).is_err());
    let view = service.view(&id, idle).unwrap();
    assert_eq!(view.summary.members.len(), 2);
    assert!(matches!(view.entries[0].body, EntryBodyV1::User { .. }));
    assert_eq!(
        view.entries
            .iter()
            .filter(|entry| matches!(entry.body, EntryBodyV1::Member { .. }))
            .count(),
        2
    );
}

#[test]
fn only_a_member_conversation_gets_the_note() {
    let fixture = FixtureV1::new("note");
    let (mut service, id) = service_with(&fixture);
    let note = service.note_for(ProviderV1::Codex, &fixture.api).unwrap();
    assert!(note.contains("You are the member \"api\" (Codex)"));
    assert!(note.contains("- web, a Claude Code session: owns web/"));
    assert!(note.contains("```pastey-message to=<member>"));
    assert!(note.contains("- user: the person you work for"));
    // Another provider in the same folder is not a member.
    assert!(service.note_for(ProviderV1::ClaudeCode, &fixture.api).is_none());
    service.set_state(&id, CollaborationStateV1::Ended).unwrap();
    assert!(service.note_for(ProviderV1::Codex, &fixture.api).is_none());
    assert_eq!(with_note(None, "task"), "task");
}

#[test]
fn a_members_turn_records_its_messages_summary_and_problems() {
    let fixture = FixtureV1::new("turn");
    let (mut service, id) = service_with(&fixture);
    let reply = format!(
        "{}{}",
        TO_WEB.replace(
            "```pastey-summary",
            "```pastey-message to=user\nsubject: Where are orders stored?\n\nI need the data source.\n```\n\n```pastey-message to=nobody\nsubject: x\n\ny\n```\n\n```pastey-summary"
        ),
        ""
    );
    assert!(service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(&reply)))
        .unwrap());
    let all = entries(&service, &id);
    let turn = all
        .iter()
        .find(|entry| matches!(entry.body, EntryBodyV1::Turn { .. }))
        .unwrap();
    assert_eq!(turn.basis, BasisV1::Fact);
    assert!(matches!(
        turn.body,
        EntryBodyV1::Turn { origin: TurnOriginV1::User, .. }
    ));
    let messages: Vec<_> = all
        .iter()
        .filter(|entry| matches!(entry.body, EntryBodyV1::Message { .. }))
        .collect();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0].status, Some(StatusV1::Waiting));
    assert_eq!(messages[0].basis, BasisV1::Claim);
    assert_eq!(messages[1].status, Some(StatusV1::Open), "to user: needs the user");
    assert!(matches!(messages[2].status, Some(StatusV1::Undeliverable { .. })));
    assert!(all
        .iter()
        .any(|entry| matches!(entry.body, EntryBodyV1::Summary { .. }) && entry.basis == BasisV1::Claim));
    // The undeliverable message is explained under Needs you.
    assert!(all.iter().any(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("nobody"))));
    assert_eq!(service.needs_you_total(), 3);
    // Recorded once, however often it is reported.
    let before = entries(&service, &id).len();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(&reply)))
        .unwrap();
    assert_eq!(entries(&service, &id).len(), before);
}

#[test]
fn a_turn_outside_any_collaboration_is_not_recorded() {
    let fixture = FixtureV1::new("outside");
    let (mut service, _) = service_with(&fixture);
    let other = fixture.root.join("other");
    fs::create_dir_all(&other).unwrap();
    assert!(!service
        .turn_ended(&ended("t1", ProviderV1::Codex, &other.canonicalize().unwrap(), Some(TO_WEB)))
        .unwrap());
    assert!(!service
        .turn_ended(&ended("t2", ProviderV1::ClaudeCode, &fixture.api, Some(TO_WEB)))
        .unwrap());
}

#[test]
fn an_approved_message_starts_the_recipients_next_turn_once_its_folder_is_free() {
    let fixture = FixtureV1::new("deliver");
    let (mut service, id) = service_with(&fixture);
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    // Waiting for approval: nothing starts.
    assert!(service.plan_starts(free).is_empty());
    let waiting: Vec<String> = entries(&service, &id)
        .into_iter()
        .filter(|entry| entry.status == Some(StatusV1::Waiting))
        .map(|entry| entry.id)
        .collect();
    service.approve(&id, &waiting).unwrap();
    // The recipient's folder is busy: still nothing.
    let web = fixture.web.clone();
    assert!(service.plan_starts(|workspace| workspace == web).is_empty());
    // Paused: nothing.
    service.set_state(&id, CollaborationStateV1::Paused).unwrap();
    assert!(service.plan_starts(free).is_empty());
    service.set_state(&id, CollaborationStateV1::Active).unwrap();
    let plans = service.plan_starts(free);
    assert_eq!(plans.len(), 1);
    let plan = &plans[0];
    assert_eq!(plan.alias, "web");
    assert_eq!(plan.provider, ProviderV1::ClaudeCode);
    assert_eq!(plan.workspace, fixture.web);
    assert!(plan.prompt.starts_with("[Maris collaboration \"orders-v2\" · 1 message for you]"));
    assert!(plan.prompt.contains("From: api (Codex) · hop 1\nsubject: Orders API now uses cursors"));
    assert!(plan.prompt.contains("not from your user"));
    assert!(plan.prompt.contains("You are the member \"web\" (Claude Code)"));
    service.started(plan, "t2").unwrap();
    // A scheduled turn not yet ended blocks another for that member.
    assert!(service.plan_starts(free).is_empty());
    // web's turn runs and replies without progress; its message carries hop 2.
    let reply = chatter_to("api");
    service
        .turn_ended(&ended("t2", ProviderV1::ClaudeCode, &fixture.web, Some(&reply)))
        .unwrap();
    let all = entries(&service, &id);
    assert!(all.iter().any(|entry| entry.status == Some(StatusV1::Included { task_id: "t2".into() })));
    assert!(all.iter().any(|entry| matches!(
        entry.body,
        EntryBodyV1::Turn { origin: TurnOriginV1::Collaboration, .. }
    )));
    assert!(all.iter().any(|entry| matches!(
        &entry.body,
        EntryBodyV1::Message { from, hop: 2, .. } if from == "web"
    )));
}

#[test]
fn the_users_own_message_needs_no_approval_and_goes_first() {
    let fixture = FixtureV1::new("user");
    let (mut service, id) = service_with(&fixture);
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    let waiting: Vec<String> = entries(&service, &id)
        .into_iter()
        .filter(|entry| entry.status == Some(StatusV1::Waiting))
        .map(|entry| entry.id)
        .collect();
    service.approve(&id, &waiting).unwrap();
    service.user_message(&id, "web", "Keep the old offset UI behind a flag.").unwrap();
    assert!(service.user_message(&id, "nobody", "x").is_err());
    let plans = service.plan_starts(free);
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].entry_ids.len(), 2);
    let prompt = &plans[0].prompt;
    let user = prompt.find("From: user (the person you work for)").unwrap();
    let agent = prompt.find("From: api (Codex)").unwrap();
    assert!(user < agent, "{prompt}");
    assert!(prompt.contains("2 messages for you"));
}

#[test]
fn a_turn_that_never_ran_pauses_its_member_with_the_reason_and_gives_up_after_three() {
    let fixture = FixtureV1::new("nonstart");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "web", "Do it.").unwrap();
    let problem = format!(
        "This folder has Claude Code project configuration that can run commands (.claude/settings.json in {}), and Claude Code has not been told to trust the folder.",
        fixture.root.display()
    );
    for attempt in 0..MAX_START_ATTEMPTS {
        let plans = service.plan_starts(free);
        assert_eq!(plans.len(), 1, "attempt {attempt}");
        let task = format!("t{attempt}");
        service.started(&plans[0], &task).unwrap();
        service
            .turn_ended_explained(
                &TurnEndedV1 {
                    state: NativeAgentTaskStateV1::Failed,
                    code: Some(START_FAILED_CODE.into()),
                    output: None,
                    ..ended(&task, ProviderV1::ClaudeCode, &fixture.web, None)
                },
                None,
                Some(&problem),
            )
            .unwrap();
        // E01: the same refusal was tried three times in one second. Now
        // the member waits for its user, with the reason, at once.
        assert!(service.plan_starts(free).is_empty(), "attempt {attempt}: paused");
        assert!(member(&service, &id, "web").paused);
        service.resume_member(&id, "web").unwrap();
    }
    assert!(service.plan_starts(free).is_empty());
    let all = entries(&service, &id);
    assert!(all.iter().any(|entry| matches!(entry.status, Some(StatusV1::Undeliverable { .. }))));
    let reasons: Vec<&String> = all
        .iter()
        .filter_map(|entry| match &entry.body {
            EntryBodyV1::Attention { text } if text.contains("could not start") => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(reasons.len(), MAX_START_ATTEMPTS as usize);
    assert!(reasons[0].contains("trust"), "{}", reasons[0]);
    assert!(!reasons[0].contains(&*fixture.root.to_string_lossy()), "no folder path: {}", reasons[0]);
    assert!(all.iter().filter(|entry| entry.needs_user()).count() >= 1);
    // A refusal before anything started pauses the same way.
    service.user_message(&id, "api", "Again.").unwrap();
    let plans = service.plan_starts(free);
    service.start_refused(&plans[0], "Claude Code is not signed in").unwrap();
    assert!(service.plan_starts(free).is_empty());
    assert!(member(&service, &id, "api").paused);
    assert!(entries(&service, &id).iter().any(|entry| matches!(
        &entry.body,
        EntryBodyV1::Attention { text } if text.contains("not signed in")
    )));
}

#[test]
fn a_failed_or_stopped_collaboration_turn_pauses_its_member() {
    let fixture = FixtureV1::new("pause");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "web", "Do it.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t1").unwrap();
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Failed,
            code: Some("native_agent_failed".into()),
            output: None,
            ..ended("t1", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    service.user_message(&id, "web", "Try again.").unwrap();
    assert!(service.plan_starts(free).is_empty(), "paused");
    let view = service.view(&id, idle).unwrap();
    assert!(view.summary.members.iter().any(|member| member.member.alias == "web" && member.member.paused));
    service.resume_member(&id, "web").unwrap();
    assert_eq!(service.plan_starts(free).len(), 1);
}

#[test]
fn messages_deeper_than_the_hop_limit_are_not_delivered() {
    let fixture = FixtureV1::new("hops");
    let (mut service, id) = service_with(&fixture);
    let (mut from, mut to) = ((ProviderV1::Codex, fixture.api.clone(), "api"), (ProviderV1::ClaudeCode, fixture.web.clone(), "web"));
    service
        .turn_ended(&ended("t0", from.0, &from.1, Some(TO_WEB)))
        .unwrap();
    for hop in 1..=HOP_LIMIT {
        let waiting: Vec<String> = entries(&service, &id)
            .into_iter()
            .filter(|entry| entry.status == Some(StatusV1::Waiting))
            .map(|entry| entry.id)
            .collect();
        assert_eq!(waiting.len(), 1, "hop {hop}");
        service.approve(&id, &waiting).unwrap();
        let plans = service.plan_starts(free);
        let task = format!("t{hop}");
        service.started(&plans[0], &task).unwrap();
        std::mem::swap(&mut from, &mut to);
        let reply = chatter_to(to.2);
        service
            .turn_ended(&ended(&task, from.0, &from.1, Some(&reply)))
            .unwrap();
    }
    let all = entries(&service, &id);
    assert!(all.iter().any(|entry| matches!(
        (&entry.body, &entry.status),
        (EntryBodyV1::Message { hop, .. }, Some(StatusV1::Undeliverable { .. })) if *hop == HOP_LIMIT + 1
    )));
    assert!(service.plan_starts(free).is_empty());
}

#[test]
fn ending_dismisses_what_waits_and_deleting_removes_the_journal() {
    let fixture = FixtureV1::new("end");
    let paths = fixture.paths();
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    let id = service.create_released("orders-v2", "", fixture.members()).unwrap();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    // Reloaded from storage, the Journal is the same.
    let reloaded = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    assert_eq!(entries(&reloaded, &id), entries(&service, &id));
    service.set_state(&id, CollaborationStateV1::Ended).unwrap();
    assert!(entries(&service, &id)
        .iter()
        .all(|entry| entry.status != Some(StatusV1::Waiting)));
    assert!(service.set_state(&id, CollaborationStateV1::Active).is_err());
    service.delete(&id).unwrap();
    let reloaded = CollaborationServiceV1::new(Some(paths)).unwrap();
    assert!(reloaded.list(idle).is_empty());
}

#[test]
fn after_a_restart_scheduled_turns_are_settled_from_their_tasks() {
    let fixture = FixtureV1::new("reconcile");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "web", "One.").unwrap();
    service.user_message(&id, "api", "Two.").unwrap();
    let plans = service.plan_starts(free);
    assert_eq!(plans.len(), 2);
    for plan in &plans {
        let task = format!("task-{}", plan.alias);
        service.started(plan, &task).unwrap();
    }
    // web's task ended while Pastey was down; api's task is unknown.
    let reply = TO_WEB.replace("to=web", "to=api");
    service
        .reconcile(|task_id| {
            (task_id == "task-web").then(|| {
                (
                    NativeAgentTaskStateV1::Completed,
                    None,
                    Some(OpaqueCapabilityPayloadV1::text_for_tests(&reply)),
                )
            })
        })
        .unwrap();
    let all = entries(&service, &id);
    assert!(all.iter().any(|entry| entry.status == Some(StatusV1::Included { task_id: "task-web".into() })));
    assert!(all.iter().any(|entry| matches!(
        &entry.body,
        EntryBodyV1::Message { from, to, .. } if from == "web" && to == "api"
    )));
    // api's message was never shown to run: it waits to be sent again.
    let plans = service.plan_starts(free);
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].alias, "api");
}

// --- M2: the auto grant, progress and the digest ---------------------------

const HOURS: u8 = 2;

fn waiting_ids(service: &CollaborationServiceV1, id: &str) -> Vec<String> {
    entries(service, id)
        .into_iter()
        .filter(|entry| entry.status == Some(StatusV1::Waiting))
        .map(|entry| entry.id)
        .collect()
}

fn member(service: &CollaborationServiceV1, id: &str, alias: &str) -> MemberV1 {
    service.item(id).unwrap().member(alias).unwrap().clone()
}

fn grant_ends(service: &CollaborationServiceV1, id: &str) -> Vec<(String, GrantEndV1)> {
    entries(service, id)
        .into_iter()
        .filter_map(|entry| match entry.body {
            EntryBodyV1::Grant { alias, change: GrantChangeV1::Ended { reason } } => Some((alias, reason)),
            _ => None,
        })
        .collect()
}

/// Runs every turn the scheduler plans, each member replying with
/// `reply(alias)`, until nothing more starts. Returns the turns it ran.
fn run_until_quiet(
    service: &mut CollaborationServiceV1,
    workspaces: &[(&str, ProviderV1, PathBuf)],
    reply: impl Fn(&str) -> String,
) -> Vec<StartPlanV1> {
    let mut ran = Vec::new();
    for round in 0..50 {
        let plans = service.plan_starts(free);
        if plans.is_empty() {
            return ran;
        }
        for plan in plans {
            let task = format!("auto-{round}-{}", plan.alias);
            service.started(&plan, &task).unwrap();
            let (_, provider, workspace) = workspaces.iter().find(|(alias, ..)| *alias == plan.alias).unwrap();
            service
                .turn_ended(&ended(&task, *provider, workspace, Some(&reply(&plan.alias))))
                .unwrap();
            ran.push(plan);
        }
    }
    panic!("the collaboration never went quiet");
}

fn reply_to(to: &str) -> String {
    TO_WEB.replace("to=web", &format!("to={to}"))
}

/// A reply that only talks: a message, no stage recorded, no file changed.
fn chatter_to(to: &str) -> String {
    format!("Thoughts.\n\n```pastey-message to={to}\nsubject: more\n\nWhat do you think?\n```\n")
}

#[test]
fn two_members_that_always_reply_stop_exactly_at_their_budget() {
    let fixture = FixtureV1::new("budget");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "web", 2, HOURS, now()).unwrap();
    service.set_grant(&id, "api", 1, HOURS, now()).unwrap();
    assert!(service.set_grant(&id, "web", 0, HOURS, now()).is_err());
    assert!(service.set_grant(&id, "web", MAX_AUTO_TURNS + 1, HOURS, now()).is_err());
    assert!(service.set_grant(&id, "web", 1, MAX_AUTO_HOURS + 1, now()).is_err());
    // The user's own message starts api's first turn, which uses no budget.
    service.user_message(&id, "api", "Tell web about the cursors.").unwrap();
    let workspaces = [
        ("api", ProviderV1::Codex, fixture.api.clone()),
        ("web", ProviderV1::ClaudeCode, fixture.web.clone()),
    ];
    let ran = run_until_quiet(&mut service, &workspaces, |alias| reply_to(if alias == "api" { "web" } else { "api" }));
    let automatic: Vec<&str> = ran.iter().filter(|plan| plan.automatic).map(|plan| plan.alias.as_str()).collect();
    assert_eq!(automatic, vec!["web", "api", "web"], "exactly 2 + 1 automatic turns");
    assert_eq!(ran.len(), 4);
    // Both grants are used up, and the last message waits for the user.
    assert!(member(&service, &id, "web").grant.is_none());
    assert!(member(&service, &id, "api").grant.is_none());
    let mut ends = grant_ends(&service, &id);
    ends.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(ends, vec![("api".into(), GrantEndV1::UsedUp), ("web".into(), GrantEndV1::UsedUp)]);
    assert_eq!(waiting_ids(&service, &id).len(), 1);
    assert_eq!(service.needs_you_total(), 1);
    // The Journal marks which turns were automatic.
    assert_eq!(
        entries(&service, &id)
            .iter()
            .filter(|entry| matches!(entry.body, EntryBodyV1::Turn { automatic: true, .. }))
            .count(),
        3
    );
}

#[test]
fn the_hop_limit_holds_across_three_members_under_auto() {
    let fixture = FixtureV1::new("hops3");
    let qa = fixture.root.join("qa");
    fs::create_dir_all(&qa).unwrap();
    let qa = qa.canonicalize().unwrap();
    let mut members = fixture.members();
    members.push(MemberInputV1 {
        options: Default::default(),
        alias: "qa".into(),
        provider: ProviderV1::Codex,
        workspace: qa.to_string_lossy().into(),
        role: "writes tests".into(),
    });
    let mut service = CollaborationServiceV1::new(None).unwrap();
    let id = service.create_released("orders-v2", "", members).unwrap();
    for alias in ["api", "web", "qa"] {
        service.set_grant(&id, alias, MAX_AUTO_TURNS, HOURS, now()).unwrap();
    }
    service.user_message(&id, "api", "Start.").unwrap();
    let workspaces = [
        ("api", ProviderV1::Codex, fixture.api.clone()),
        ("web", ProviderV1::ClaudeCode, fixture.web.clone()),
        ("qa", ProviderV1::Codex, qa),
    ];
    let next = |alias: &str| chatter_to(match alias { "api" => "web", "web" => "qa", _ => "api" });
    let ran = run_until_quiet(&mut service, &workspaces, next);
    // Chatter: hops 1 to 4 each start a turn; the fifth is refused.
    assert_eq!(ran.iter().filter(|plan| plan.automatic).count(), usize::from(HOP_LIMIT));
    assert!(entries(&service, &id).iter().any(|entry| matches!(
        (&entry.body, &entry.status),
        (EntryBodyV1::Message { hop, .. }, Some(StatusV1::Undeliverable { .. })) if *hop == HOP_LIMIT + 1
    )));
}

#[test]
fn a_turn_that_makes_progress_starts_the_depth_again_so_work_runs_until_its_grants_end() {
    // P05: two members reproducing each other's work, each turn recording a
    // stage, were cut off at depth 5 with turns left in their grants.
    let fixture = FixtureV1::new("hops-progress");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "api", 4, HOURS, now()).unwrap();
    service.set_grant(&id, "web", 4, HOURS, now()).unwrap();
    service.user_message(&id, "api", "Start.").unwrap();
    let workspaces = [
        ("api", ProviderV1::Codex, fixture.api.clone()),
        ("web", ProviderV1::ClaudeCode, fixture.web.clone()),
    ];
    // Every reply records a stage: its message goes at depth 1 again.
    let ran = run_until_quiet(&mut service, &workspaces, |alias| reply_to(if alias == "api" { "web" } else { "api" }));
    let automatic = ran.iter().filter(|plan| plan.automatic).count();
    assert_eq!(automatic, 8, "both grants used up, past the depth limit");
    assert!(automatic > usize::from(HOP_LIMIT));
    let all = entries(&service, &id);
    assert!(all.iter().all(|entry| !matches!(&entry.body, EntryBodyV1::Message { hop, .. } if *hop > 1)));
    assert!(!all.iter().any(|entry| matches!(entry.status, Some(StatusV1::Undeliverable { .. }))));
    // Without progress, depth grows again from the last stage: three
    // chatty replies after one with a stage reach 4, and the next is refused.
    let fixture = FixtureV1::new("hops-mixed");
    let (mut service, id) = service_with(&fixture);
    let (mut from, mut to) = ((ProviderV1::Codex, fixture.api.clone(), "api"), (ProviderV1::ClaudeCode, fixture.web.clone(), "web"));
    service.turn_ended(&ended("m0", from.0, &from.1, Some(&chatter_to("web")))).unwrap();
    let mut hops = Vec::new();
    for (index, reply_with_stage) in [false, true, false, false, false, false].into_iter().enumerate() {
        let waiting = waiting_ids(&service, &id);
        if waiting.is_empty() {
            break;
        }
        service.approve(&id, &waiting).unwrap();
        let plans = service.plan_starts(free);
        let task = format!("m{}", index + 1);
        service.started(&plans[0], &task).unwrap();
        std::mem::swap(&mut from, &mut to);
        let reply = if reply_with_stage { reply_to(to.2) } else { chatter_to(to.2) };
        service.turn_ended(&ended(&task, from.0, &from.1, Some(&reply))).unwrap();
        let last = entries(&service, &id).into_iter().rev().find_map(|entry| match entry.body {
            EntryBodyV1::Message { hop, .. } => Some((hop, matches!(entry.status, Some(StatusV1::Undeliverable { .. })))),
            _ => None,
        });
        hops.push(last.unwrap());
    }
    assert_eq!(hops, vec![(2, false), (1, false), (2, false), (3, false), (4, false), (5, true)]);
    assert!(entries(&service, &id).iter().any(|entry| matches!(
        &entry.body,
        EntryBodyV1::Attention { text } if text.contains("5 messages deep with no progress")
    )));
}

#[test]
fn summaries_and_messages_to_the_user_never_start_a_turn_even_under_auto() {
    let fixture = FixtureV1::new("quiet");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "web", 3, HOURS, now()).unwrap();
    service.set_grant(&id, "api", 3, HOURS, now()).unwrap();
    let reply = "Done.\n\n```pastey-message to=user\nsubject: Keep offset behind a flag?\n\nYes or no.\n```\n\n```pastey-summary\ndone: cursors\n```\n";
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(reply)))
        .unwrap();
    assert!(service.plan_starts(free).is_empty());
    assert_eq!(member(&service, &id, "web").grant.unwrap().used, 0);
    assert_eq!(service.needs_you_total(), 1);
}

#[test]
fn an_automatic_turn_that_fails_at_once_pauses_the_member_and_uses_no_budget() {
    let fixture = FixtureV1::new("fail-at-once");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "web", 3, HOURS, now()).unwrap();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    let plans = service.plan_starts(free);
    assert!(plans[0].automatic);
    service.started(&plans[0], "t2").unwrap();
    assert_eq!(member(&service, &id, "web").grant.unwrap().used, 1);
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Failed,
            code: Some("native_agent_failed".into()),
            ..ended("t2", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    let web = member(&service, &id, "web");
    assert!(web.paused);
    assert_eq!(web.grant.unwrap().used, 0, "given back");
    assert!(web.auto_starts.is_empty());
    assert!(entries(&service, &id).iter().any(|entry| matches!(
        &entry.body,
        EntryBodyV1::Attention { text } if text.contains("before doing anything") && text.contains("used none")
    )));
    // A turn that failed after doing something counts.
    service.resume_member(&id, "web").unwrap();
    service
        .turn_ended(&ended("t3", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t4").unwrap();
    let mut activity = TaskActivityV1::new(now());
    activity.apply(
        NativeActivityV1::Started { id: "c".into(), label: "npm test".into(), command: true },
        None,
    );
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Failed,
            code: Some("native_agent_failed".into()),
            activity: Some(activity),
            ..ended("t4", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    let web = member(&service, &id, "web");
    assert!(web.paused);
    assert_eq!(web.grant.unwrap().used, 1);
}

#[test]
fn stop_pauses_a_member_with_a_grant_and_its_turn_counts() {
    let fixture = FixtureV1::new("stop");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "web", 3, HOURS, now()).unwrap();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t2").unwrap();
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Cancelled,
            code: Some("native_agent_cancelled".into()),
            ..ended("t2", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    let web = member(&service, &id, "web");
    assert!(web.paused);
    assert_eq!(web.grant.unwrap().used, 1);
    // Paused: another message for it waits, even with turns left.
    service
        .turn_ended(&ended("t3", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    assert!(service.plan_starts(free).is_empty());
}

#[test]
fn a_grant_expires_and_what_waited_for_it_needs_approval_again() {
    let fixture = FixtureV1::new("expiry");
    let (mut service, id) = service_with(&fixture);
    let start = now();
    service.set_grant(&id, "web", 3, 1, start).unwrap();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    assert!(entries(&service, &id).iter().any(|entry| entry.status == Some(StatusV1::Auto { attempts: 0 })));
    assert_eq!(service.needs_you_total(), 0, "nothing waits for the user");
    assert!(service.plan_starts_at(start + HOUR, free).is_empty(), "expired");
    service.settle_grants(start + HOUR).unwrap();
    assert_eq!(grant_ends(&service, &id), vec![("web".into(), GrantEndV1::Expired)]);
    assert_eq!(waiting_ids(&service, &id).len(), 1);
    assert_eq!(service.needs_you_total(), 1);
}

#[test]
fn the_device_starts_at_most_thirty_automatic_turns_an_hour() {
    let fixture = FixtureV1::new("hourly");
    let (mut service, id) = service_with(&fixture);
    let start = now();
    service.set_grant(&id, "web", MAX_AUTO_TURNS, MAX_AUTO_HOURS, start).unwrap();
    service
        .item_mut(&id)
        .unwrap()
        .member_mut("api")
        .unwrap()
        .auto_starts = (0..MAX_AUTO_TURNS_PER_HOUR as i64).map(|minute| start - 60 * minute).collect();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    assert!(service.plan_starts_at(start, free).is_empty());
    // X4: the member held back says so, and when a turn may start, instead
    // of showing as idle with messages waiting.
    assert!(
        matches!(condition(&service, &id, "web"), MemberConditionV1::Throttled { until } if (until - (start - 60 * 29 + HOUR)).abs() <= 2),
        "{:?}",
        condition(&service, &id, "web")
    );
    assert!(matches!(condition(&service, &id, "api"), MemberConditionV1::Idle), "api has nothing waiting for it");
    // An hour on, the device's bound has room again.
    let later = start + HOUR;
    let plans = service.plan_starts_at(later, free);
    assert_eq!(plans.len(), 1);
    assert!(plans[0].automatic);
}

#[test]
fn approving_a_message_spares_the_grant() {
    let fixture = FixtureV1::new("spare");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "web", 3, HOURS, now()).unwrap();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    let auto: Vec<String> = entries(&service, &id)
        .into_iter()
        .filter(|entry| matches!(entry.status, Some(StatusV1::Auto { .. })))
        .map(|entry| entry.id)
        .collect();
    service.approve(&id, &auto).unwrap();
    let plans = service.plan_starts(free);
    assert!(!plans[0].automatic);
    service.started(&plans[0], "t2").unwrap();
    assert_eq!(member(&service, &id, "web").grant.unwrap().used, 0);
    assert!(member(&service, &id, "web").auto_task.is_none());
}

#[test]
fn a_grant_survives_a_restart_and_withdrawing_it_returns_messages_to_approval() {
    let fixture = FixtureV1::new("restart-grant");
    let paths = fixture.paths();
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    let id = service.create_released("orders-v2", "", fixture.members()).unwrap();
    service.set_grant(&id, "web", 3, HOURS, now()).unwrap();
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)))
        .unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t2").unwrap();
    // Pastey restarts; the automatic turn's task is unknown, so it never ran.
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    assert_eq!(member(&service, &id, "web").grant.as_ref().unwrap().used, 1);
    service.reconcile(|_| None).unwrap();
    let web = member(&service, &id, "web");
    assert_eq!(web.grant.unwrap().used, 0, "given back");
    assert!(web.auto_task.is_none());
    assert!(entries(&service, &id).iter().any(|entry| entry.status == Some(StatusV1::Auto { attempts: 0 })));
    service.withdraw_grant(&id, "web").unwrap();
    assert_eq!(waiting_ids(&service, &id).len(), 1);
    let withdrawn = entries(&service, &id)
        .into_iter()
        .find(|entry| matches!(entry.body, EntryBodyV1::Grant { change: GrantChangeV1::Ended { .. }, .. }))
        .unwrap();
    assert_eq!(withdrawn.basis, BasisV1::User);
    let reloaded = CollaborationServiceV1::new(Some(paths)).unwrap();
    assert!(member(&reloaded, &id, "web").grant.is_none());
    // Ending a collaboration ends its grants.
    service.set_grant(&id, "api", 2, HOURS, now()).unwrap();
    service.set_state(&id, CollaborationStateV1::Ended).unwrap();
    assert!(member(&service, &id, "api").grant.is_none());
    assert!(service.set_grant(&id, "api", 2, HOURS, now()).is_err());
}

#[test]
fn a_prompt_tells_the_member_what_changed_since_its_last_turn() {
    let fixture = FixtureV1::new("digest");
    let (mut service, id) = service_with(&fixture);
    // web's own earlier turn.
    service
        .turn_ended(&ended("t0", ProviderV1::ClaudeCode, &fixture.web, Some("Fixed the CSS.")))
        .unwrap();
    let reply = TO_WEB.replace(
        "```pastey-summary",
        "```pastey-message to=user\nsubject: Keep offset behind a flag?\n\nYes or no.\n```\n\n```pastey-summary",
    );
    let mut activity = TaskActivityV1::new(now());
    activity.apply(
        NativeActivityV1::FilesChanged(vec![fixture.api.join("orders.py"), fixture.api.join("tests.py")]),
        Some(&fixture.api),
    );
    service
        .turn_ended(&TurnEndedV1 {
            activity: Some(activity),
            ..ended("t1", ProviderV1::Codex, &fixture.api, Some(&reply))
        })
        .unwrap();
    let turn = entries(&service, &id)
        .into_iter()
        .find_map(|entry| match entry.body {
            EntryBodyV1::Turn { task_id, activity, .. } if task_id == "t1" => activity,
            _ => None,
        })
        .unwrap();
    assert_eq!(turn.files, vec!["orders.py", "tests.py"]);
    service.approve(&id, &waiting_ids(&service, &id)).unwrap();
    let plans = service.plan_starts(free);
    let prompt = &plans[0].prompt;
    assert!(prompt.contains("Since your last turn:\n- api: 1 turn (1 completed), 2 files reported changed\n"), "{prompt}");
    assert!(prompt.contains("- api's summary (its statement): done: reviewed pagination\n"), "{prompt}");
    assert!(prompt.contains("- api asked user (still open): Keep offset behind a flag?\n"), "{prompt}");
    // Before the digest, the messages; after it, the note.
    let digest = prompt.find("Since your last turn").unwrap();
    assert!(prompt.find("--- end ---").unwrap() < digest);
    assert!(digest < prompt.find("[Maris collaboration \"orders-v2\"]").unwrap());
    // api's prompt has nothing new since its own turn.
    service.user_message(&id, "api", "Thanks.").unwrap();
    let plans = service.plan_starts(free);
    let api = plans.iter().find(|plan| plan.alias == "api").unwrap();
    assert!(!api.prompt.contains("Since your last turn"), "{}", api.prompt);
}

// --- M3: joining, roles and goal, decisions, file state -----------------

fn folder(fixture: &FixtureV1, name: &str) -> PathBuf {
    let path = fixture.root.join(name);
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}

fn docs_member(workspace: &Path) -> MemberInputV1 {
    MemberInputV1 {
        options: Default::default(),
        alias: "docs".into(),
        provider: ProviderV1::Codex,
        workspace: workspace.to_string_lossy().into(),
        role: "owns the API docs".into(),
    }
}

const DECIDED: &str = "Done.\n\n```pastey-summary\ndone: switched list_orders to cursors\ndecisions: nextCursor is opaque base64; offset is rejected with 400\nopen: web still sends offset\nnext: add tests\n```\n";

/// A collaboration with history: an api turn with a summary and decisions,
/// a message to web waiting for approval, and a question to the user.
fn with_history(fixture: &FixtureV1) -> (CollaborationServiceV1, String) {
    let (mut service, id) = service_with(fixture);
    service
        .turn_ended(&ended("t1", ProviderV1::Codex, &fixture.api, Some(DECIDED)))
        .unwrap();
    let reply = TO_WEB.replace(
        "```pastey-summary",
        "```pastey-message to=user\nsubject: Keep offset behind a flag?\n\nYes or no.\n```\n\n```pastey-summary",
    );
    service
        .turn_ended(&ended("t2", ProviderV1::Codex, &fixture.api, Some(&reply)))
        .unwrap();
    (service, id)
}

#[test]
fn a_member_added_later_gets_the_briefing_on_its_first_turn_only() {
    let fixture = FixtureV1::new("join");
    let docs = folder(&fixture, "docs");
    let (mut service, id) = with_history(&fixture);
    let summary = entries(&service, &id)
        .into_iter()
        .find(|entry| matches!(&entry.body, EntryBodyV1::Summary { summary } if summary.decisions.is_some()))
        .unwrap();
    service.decide(&id, &summary.id, true).unwrap();
    // A conversation already in a collaboration, a taken alias, and the
    // user's alias are refused.
    let mut taken = docs_member(&fixture.api);
    taken.alias = "api2".into();
    assert!(service.add_member(&id, taken, None).is_err());
    let mut same = docs_member(&docs);
    same.alias = "web".into();
    assert!(service.add_member(&id, same, None).is_err());
    service
        .add_member(&id, docs_member(&docs), Some("Read the briefing and list the open items."))
        .unwrap();
    let joined = entries(&service, &id)
        .into_iter()
        .find(|entry| matches!(&entry.body, EntryBodyV1::Member { alias, .. } if alias == "docs"))
        .unwrap();
    assert_eq!(joined.basis, BasisV1::User);
    assert_eq!(member(&service, &id, "docs").joined_seq, joined.seq);

    // Its first message needs no approval, and its prompt is the briefing.
    let plans = service.plan_starts(free);
    let plan = plans.iter().find(|plan| plan.alias == "docs").unwrap();
    let prompt = &plan.prompt;
    assert!(prompt.len() <= MAX_PROMPT_BYTES);
    assert!(prompt.contains("[Maris briefing for docs: what happened in \"orders-v2\" before your first turn]"), "{prompt}");
    assert!(prompt.contains("Open items (Maris's record):\n"), "{prompt}");
    assert!(prompt.contains("- message from api to web, waiting for the user's approval: \"Orders API now uses cursors\""), "{prompt}");
    assert!(prompt.contains("- api asked user, not yet answered (statement): \"Keep offset behind a flag?\""), "{prompt}");
    assert!(prompt.contains("Each member's latest summary:\n- api, just now (statement): done: reviewed pagination; open: web still uses offset"), "{prompt}");
    assert!(prompt.contains("- api (statement, confirmed by the user (user)): nextCursor is opaque base64; offset is rejected with 400"), "{prompt}");
    assert!(prompt.contains("Recent turns, oldest first (Maris's record):\n- api: completed just now; completed just now"), "{prompt}");
    // Then the user's message, then the note with the roles.
    assert!(prompt.contains("From: user (the person you work for)\n\nRead the briefing and list the open items."));
    assert!(prompt.contains("- docs (you), a Codex session: owns the API docs"));
    assert!(prompt.contains("- web, a Claude Code session: owns web/"));
    assert!(!prompt.contains("Since your last turn"));
    // Other members' prompts carry no briefing: they have had turns, or
    // joined before anything happened.
    service.started(plan, "d1").unwrap();
    service
        .turn_ended(&ended("d1", ProviderV1::Codex, &docs, Some("Open: web's offset; user's flag question.")))
        .unwrap();
    service.user_message(&id, "docs", "Anything new?").unwrap();
    let plans = service.plan_starts(free);
    let again = plans.iter().find(|plan| plan.alias == "docs").unwrap();
    assert!(!again.prompt.contains("[Maris briefing"), "{}", again.prompt);
}

#[test]
fn a_briefing_stays_within_its_bound_and_says_when_nothing_happened() {
    let fixture = FixtureV1::new("bound");
    let docs = folder(&fixture, "docs");
    let (mut service, id) = service_with(&fixture);
    service.add_member(&id, docs_member(&docs), None).unwrap();
    let context = service.turn_context(ProviderV1::Codex, &docs, "hello").unwrap();
    assert!(context.contains("Nothing has happened in this collaboration yet."), "{context}");
    assert!(context.contains("- none"));
    // A long Journal: the briefing is cut, with a pointer, never over its bound.
    for index in 0..60 {
        let long = format!(
            "x\n\n```pastey-message to=web\nsubject: item {index} {}\n\nbody\n```\n\n```pastey-summary\ndone: {}\ndecisions: {}\n```\n",
            "s".repeat(100),
            "d".repeat(300),
            "k".repeat(300)
        );
        service
            .turn_ended(&ended(&format!("t{index}"), ProviderV1::Codex, &fixture.api, Some(&long)))
            .unwrap();
    }
    let context = service.turn_context(ProviderV1::Codex, &docs, "hello").unwrap();
    let briefing_end = context.find("[End of Maris briefing]").unwrap();
    assert!(briefing_end <= MAX_BRIEFING_BYTES, "{briefing_end}");
    // One section never takes it all: 20 waiting and 40 identical notices
    // read as 15 lines and a count.
    assert!(context.contains("(×40)"), "{context}");
    assert!(context.contains("- and 6 more open items (in the Journal)"), "{context}");
    assert!(context.contains("Decisions recorded:"));
    // A user's task that leaves only a little room: the briefing is cut,
    // with a pointer, and the whole stays within the bound.
    let task = "y".repeat(9000);
    let context = service.turn_context(ProviderV1::Codex, &docs, &task).unwrap();
    assert!(context.contains("[Maris briefing"));
    assert!(context.contains("(more in the Journal; ask a member or user)"), "{context}");
    assert!(context.len() + task.len() <= MAX_PROMPT_BYTES);
    // A user's task that leaves no room: the note only.
    let big = "y".repeat(MAX_PROMPT_BYTES - 1500);
    let context = service.turn_context(ProviderV1::Codex, &docs, &big).unwrap();
    assert!(!context.contains("[Maris briefing"));
    assert!(context.starts_with("[Maris collaboration"));
    // A member that has had a turn gets the note only.
    let api = service.turn_context(ProviderV1::Codex, &fixture.api, "hello").unwrap();
    assert!(api.starts_with("[Maris collaboration"));
}

#[test]
fn removing_a_member_ends_its_grant_and_what_waited_for_it() {
    let fixture = FixtureV1::new("remove");
    let docs = folder(&fixture, "docs");
    let (mut service, id) = with_history(&fixture);
    // Two members are the minimum.
    assert!(service.remove_member(&id, "web").is_err());
    service.add_member(&id, docs_member(&docs), None).unwrap();
    service.set_grant(&id, "web", 3, HOURS, now()).unwrap();
    // A turn Pastey runs for it must end first.
    let plans = service.plan_starts(free);
    let plan = plans.iter().find(|plan| plan.alias == "web").unwrap().clone();
    service.started(&plan, "w1").unwrap();
    assert!(service.remove_member(&id, "web").is_err());
    service
        .turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some(&reply_to("api"))))
        .unwrap();
    service.user_message(&id, "web", "One more thing.").unwrap();
    service.remove_member(&id, "web").unwrap();
    let journal = entries(&service, &id);
    assert!(journal.iter().any(|entry| entry.status
        == Some(StatusV1::Undeliverable { reason: "web left the collaboration".into() })));
    assert!(grant_ends(&service, &id).contains(&("web".into(), GrantEndV1::Withdrawn)));
    assert!(journal.iter().any(|entry| matches!(
        &entry.body,
        EntryBodyV1::Member { alias, change: MemberChangeV1::Left, .. } if alias == "web"
    )));
    assert!(service.note_for(ProviderV1::ClaudeCode, &fixture.web).is_none());
    // Its folder can join again, and gets a briefing again; the briefing
    // marks what it said before as from a member that left.
    let mut back = fixture.members().remove(1);
    back.alias = "web2".into();
    service.add_member(&id, back, None).unwrap();
    let context = service.turn_context(ProviderV1::ClaudeCode, &fixture.web, "hi").unwrap();
    assert!(context.contains("[Maris briefing for web2"), "{context}");
    assert!(context.contains("web (no longer a member)"), "{context}");
}

#[test]
fn the_goal_roles_and_decisions_are_the_users_and_reach_the_next_turn() {
    let fixture = FixtureV1::new("edit");
    let (mut service, id) = with_history(&fixture);
    // web's own turn, so its next prompt has the digest.
    service
        .turn_ended(&ended("w0", ProviderV1::ClaudeCode, &fixture.web, Some("ok")))
        .unwrap();
    service.set_goal(&id, "Ship cursor pagination by Friday").unwrap();
    service.set_role(&id, "api", "owns api/ and the OpenAPI file").unwrap();
    assert!(service.set_role(&id, "nobody", "x").is_err());
    assert!(service.set_goal(&id, &"g".repeat(MAX_GOAL_CHARS + 1)).is_err());
    let journal = entries(&service, &id);
    let no_decisions = journal
        .iter()
        .find(|entry| matches!(&entry.body, EntryBodyV1::Summary { summary } if summary.decisions.is_none()))
        .unwrap();
    assert!(service.decide(&id, &no_decisions.id, true).is_err());
    let with_decisions = journal
        .iter()
        .find(|entry| matches!(&entry.body, EntryBodyV1::Summary { summary } if summary.decisions.is_some()))
        .unwrap();
    service.decide(&id, &with_decisions.id, true).unwrap();
    service.decide(&id, &with_decisions.id, false).unwrap();
    // The same choice twice is one entry.
    service.decide(&id, &with_decisions.id, false).unwrap();
    let decided = entries(&service, &id)
        .iter()
        .filter(|entry| matches!(&entry.body, EntryBodyV1::User { action: UserActionV1::Decided { .. } }))
        .count();
    assert_eq!(decided, 2);
    service.approve(&id, &waiting_ids(&service, &id)).unwrap();
    let plans = service.plan_starts(free);
    let prompt = &plans.iter().find(|plan| plan.alias == "web").unwrap().prompt;
    assert!(prompt.contains("- user changed the goal to: Ship cursor pagination by Friday\n"), "{prompt}");
    assert!(prompt.contains("- user changed api's role to: owns api/ and the OpenAPI file\n"), "{prompt}");
    assert!(prompt.contains("- user rejected api's decisions\n"), "{prompt}");
    assert!(prompt.contains("Goal: Ship cursor pagination by Friday\n"));
    assert!(prompt.contains("- api, a Codex session: owns api/ and the OpenAPI file\n"));
    service.set_state(&id, CollaborationStateV1::Ended).unwrap();
    assert!(service.set_goal(&id, "again").is_err());
}

#[test]
fn file_state_comes_from_scans_at_each_turns_start_and_end() {
    let fixture = FixtureV1::new("files");
    fs::write(fixture.api.join("orders.py"), "v1").unwrap();
    let paths = fixture.paths();
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    let scan = || manifest::scan(&fixture.api);

    // Turn 1: a shell command adds a file and changes another.
    service.turn_starting(&id, "api", scan()).unwrap();
    std::process::Command::new("sh")
        .arg("-c")
        .arg("echo v2 >> orders.py && echo t > test_orders.py")
        .current_dir(&fixture.api)
        .status()
        .unwrap();
    service
        .turn_ended_observed(&ended("t1", ProviderV1::Codex, &fixture.api, Some("done")), Some(scan()))
        .unwrap();
    let files = |service: &CollaborationServiceV1, task: &str| {
        entries(service, &id).into_iter().find_map(|entry| match entry.body {
            EntryBodyV1::Turn { task_id, files, .. } if task_id == task => files,
            _ => None,
        })
    };
    let Some(FileStateV1::Observed { changes }) = files(&service, "t1") else {
        panic!("observed");
    };
    assert_eq!((changes.added, changes.changed, changes.total), (vec!["test_orders.py".into()], vec!["orders.py".into()], 2));

    // Between turns, someone else edits a file, across a restart: recorded
    // once, as outside the collaboration's turns, and not as turn 2's.
    drop(service);
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(fixture.api.join("README.md"), "by hand").unwrap();
    let mut service = CollaborationServiceV1::new(Some(paths)).unwrap();
    service.turn_starting(&id, "api", scan()).unwrap();
    service
        .turn_ended_observed(&ended("t2", ProviderV1::Codex, &fixture.api, Some("done")), Some(scan()))
        .unwrap();
    let outside: Vec<FileChangesV1> = entries(&service, &id)
        .into_iter()
        .filter_map(|entry| match entry.body {
            EntryBodyV1::FilesOutside { changes, .. } => Some(changes),
            _ => None,
        })
        .collect();
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0].added, vec!["README.md"]);
    assert!(matches!(files(&service, "t2"), Some(FileStateV1::Observed { changes }) if changes.is_empty()));
    // A start that is retried records nothing twice.
    service.turn_starting(&id, "api", scan()).unwrap();
    assert_eq!(
        entries(&service, &id).iter().filter(|entry| matches!(entry.body, EntryBodyV1::FilesOutside { .. })).count(),
        1
    );

    // A folder over the bounds: the turn says so, and claims nothing.
    let over = manifest::scan_within(&fixture.api, 1, manifest::MAX_SCAN_TIME);
    service.turn_starting(&id, "api", over.clone()).unwrap();
    service
        .turn_ended_observed(&ended("t3", ProviderV1::Codex, &fixture.api, Some("done")), Some(over))
        .unwrap();
    assert!(matches!(
        files(&service, "t3"),
        Some(FileStateV1::Unavailable { reason }) if reason.contains("more than 1 files")
    ));
    // A turn whose start Pastey did not scan claims nothing either.
    service
        .turn_ended_observed(&ended("t4", ProviderV1::Codex, &fixture.api, Some("done")), Some(scan()))
        .unwrap();
    assert!(matches!(files(&service, "t4"), Some(FileStateV1::Unavailable { .. })));

    // web, joining later, reads the file state in its briefing.
    let context = service.turn_context(ProviderV1::ClaudeCode, &fixture.web, "hi").unwrap();
    assert!(context.contains("- api's folder: README.md (outside the collaboration's turns), orders.py (api's turn), test_orders.py (api's turn)"), "{context}");
    // Deleting the collaboration deletes its manifests.
    service.delete(&id).unwrap();
    let left = fs::read_dir(fixture.root.join("app-data/collaboration-manifests"))
        .map(|listing| listing.count())
        .unwrap_or(0);
    assert_eq!(left, 0);
}

#[test]
fn a_members_model_and_effort_reach_every_turn_the_collaboration_starts() {
    let fixture = FixtureV1::new("options");
    let paths = fixture.paths();
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    let options = crate::native_agent::NativeSessionOptionsV1 {
        model: Some("claude-sonnet-5-5".into()),
        effort: Some("xhigh".into()),
    };
    service.set_member_options(&id, "web", options.clone()).unwrap();
    // Unchanged options write nothing more.
    service.set_member_options(&id, "web", options.clone()).unwrap();
    assert_eq!(
        entries(&service, &id)
            .iter()
            .filter(|entry| matches!(&entry.body, EntryBodyV1::User { action: UserActionV1::OptionsChanged { .. } }))
            .count(),
        1
    );
    service.user_message(&id, "web", "Do it.").unwrap();
    let plans = service.plan_starts(free);
    assert_eq!(plans[0].options, options);
    // Survives a restart.
    let reloaded = CollaborationServiceV1::new(Some(paths)).unwrap();
    assert_eq!(member(&reloaded, &id, "web").options, options);
    // Invalid identifiers are refused.
    assert!(service
        .set_member_options(&id, "web", crate::native_agent::NativeSessionOptionsV1 { model: Some("-x".into()), effort: None })
        .is_err());
}

fn waiting_on_approval(_: &Path) -> MemberRuntimeV1 {
    MemberRuntimeV1 {
        busy: true,
        unresolved: None,
        live: Some(crate::native_agent::RunningTurnV1 {
            task_id: "t1".into(),
            capability_id: CODEX_CAPABILITY_ID.into(),
            activity: None,
            awaiting_decision: true,
            decisions: Vec::new(),
        }),
    }
}

#[test]
fn a_running_turn_waiting_for_a_native_decision_needs_the_user() {
    let fixture = FixtureV1::new("native-wait");
    let (mut service, id) = service_with(&fixture);
    assert_eq!(service.needs_you_total_with(idle), 0);
    // E01: codex waited 47 minutes on an approval while showing "Working".
    assert_eq!(service.needs_you_total_with(waiting_on_approval), 2, "one per waiting member");
    assert_eq!(service.view(&id, waiting_on_approval).unwrap().summary.needs_you, 2);
    // Recorded once per turn in the Journal, as a Pastey fact that is not
    // itself a second item to answer.
    let waits = vec![(fixture.api.clone(), "t1".to_owned())];
    service.note_native_waits(&waits).unwrap();
    service.note_native_waits(&waits).unwrap();
    let noted: Vec<EntryV1> = entries(&service, &id)
        .into_iter()
        .filter(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("waits for a decision")))
        .collect();
    assert_eq!(noted.len(), 1);
    assert_eq!(noted[0].member.as_deref(), Some("api"));
    assert!(!noted[0].needs_user());
    // An ended collaboration asks nothing.
    service.set_state(&id, CollaborationStateV1::Ended).unwrap();
    assert_eq!(service.needs_you_total_with(waiting_on_approval), 0);
}

#[test]
fn ending_names_the_turns_the_collaboration_started_to_stop() {
    let fixture = FixtureV1::new("end-stop");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "web", "Do it.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t-web").unwrap();
    assert_eq!(service.started_turns(&id).unwrap(), vec!["t-web".to_owned()]);
    assert_eq!(service.local_member_folder(&id, "web").unwrap(), fixture.web);
    assert!(service.local_member_folder(&id, "nobody").is_err());
}

#[test]
fn paths_are_left_out_of_a_start_problem() {
    let folder = Path::new("/Users/someone/project");
    let text = redact_paths(
        "Configuration (.claude/settings.json in /Users/someone/project) and (.mcp.json in /Users/someone). Also C:\\Users\\x\\y, ~/z.",
        folder,
    );
    assert!(!text.contains("/Users"), "{text}");
    assert!(!text.contains("C:\\"), "{text}");
    assert!(!text.contains("~/"), "{text}");
    assert!(text.contains("its folder"), "{text}");
    assert_eq!(bound_text(&"é".repeat(600), 1024).len() <= 1024, true);
}

fn choice(kind: &str, profile: Option<ExecutionProfileV1>, confirmed: bool) -> ExecutionChoiceInputV1 {
    ExecutionChoiceInputV1 { kind: kind.into(), profile, confirmed }
}

#[test]
fn execution_profiles_resolve_member_then_collaboration_then_the_users_default() {
    let fixture = FixtureV1::new("execution");
    let paths = fixture.paths();
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    let unattended = ExecutionProfileV1::unattended_engineering();
    let source = |service: &CollaborationServiceV1, alias: &str| {
        service
            .view(&id, idle)
            .unwrap()
            .summary
            .members
            .into_iter()
            .find(|member| member.member.alias == alias)
            .unwrap()
            .effective_execution
    };
    // Nothing chosen anywhere: nothing passed.
    assert_eq!(source(&service, "web").source, ExecutionSourceV1::None);
    assert_eq!(source(&service, "web").name, "Ask");
    // A default needs the user's explicit consent, then every member
    // inherits it, also after a restart.
    assert!(service.set_execution_default(Some(unattended.clone()), false).is_err());
    service.set_execution_default(Some(unattended.clone()), true).unwrap();
    assert_eq!(source(&service, "web").source, ExecutionSourceV1::Default);
    assert!(source(&service, "web").lines.iter().any(|line| line.contains("Denied: Bash(git push)")));
    assert!(source(&service, "api").lines.iter().any(|line| line.contains("not a boundary")), "auto-review is labelled a judgement");
    service.user_message(&id, "web", "Do it.").unwrap();
    assert_eq!(service.plan_starts(free)[0].execution.as_ref(), Some(&unattended));
    let reloaded = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    assert_eq!(reloaded.execution_default().map(|default| default.profile), Some(unattended.clone()));
    // The collaboration can ask instead; a member can choose its own.
    service.set_execution(&id, None, choice("ask", None, false)).unwrap();
    assert_eq!(source(&service, "web").source, ExecutionSourceV1::Collaboration);
    assert!(service.plan_starts(free)[0].execution.is_none());
    assert!(service.set_execution(&id, Some("web"), choice("profile", Some(unattended.clone()), false)).is_err());
    service.set_execution(&id, Some("web"), choice("profile", Some(unattended.clone()), true)).unwrap();
    assert_eq!(source(&service, "web").source, ExecutionSourceV1::Member);
    assert_eq!(source(&service, "api").source, ExecutionSourceV1::Collaboration);
    // A profile that could escape the sandbox is refused at any level.
    let mut wide = unattended.clone();
    wide.codex.sandbox = Some("danger-full-access".into());
    assert!(service.set_execution(&id, None, choice("profile", Some(wide.clone()), true)).is_err());
    assert!(service.set_execution_default(Some(wide), true).is_err());
    // Revoking the default leaves nothing behind it.
    service.set_execution(&id, None, choice("inherit", None, false)).unwrap();
    service.set_execution_default(None, false).unwrap();
    assert_eq!(source(&service, "api").source, ExecutionSourceV1::None);
    assert!(CollaborationServiceV1::new(Some(paths)).unwrap().execution_default().is_none());
    // Each change is the user's, recorded on this device only.
    let changes = entries(&service, &id)
        .into_iter()
        .filter(|entry| matches!(&entry.body, EntryBodyV1::User { action: UserActionV1::ExecutionChanged { .. } }))
        .count();
    assert_eq!(changes, 3);
}

#[test]
fn a_new_collaboration_starts_no_turn_until_every_member_is_ready() {
    let fixture = FixtureV1::new("readiness");
    let mut service = CollaborationServiceV1::new(None).unwrap();
    let id = service.create("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    service.user_message(&id, "api", "Investigate.").unwrap();
    service.user_message(&id, "web", "Investigate.").unwrap();
    // E01: one member started while the other could not; now nothing starts.
    assert!(service.plan_starts(free).is_empty());
    assert!(!service.view(&id, idle).unwrap().summary.released);
    let ready = |alias: &str, ok: bool| readiness::MemberReadinessV1 {
        alias: alias.into(),
        provider: ProviderV1::Codex,
        ready: ok,
        checks: Vec::new(),
        facts: vec![readiness::FactV1 { text: format!("{alias} can run cargo"), basis: readiness::FactBasisV1::Probed }],
    };
    assert!(service.release(&id, &[ready("api", true), ready("web", false)], false).is_err());
    assert!(service.release(&id, &[ready("api", true)], false).is_err(), "every member must be covered");
    assert!(service.plan_starts(free).is_empty());
    service.release(&id, &[ready("api", true), ready("web", true)], false).unwrap();
    // Released: both start together, and each one's prompt tells it what
    // the other can do, with how that is known.
    let plans = service.plan_starts(free);
    assert_eq!(plans.len(), 2);
    for plan in &plans {
        assert!(plan.prompt.contains("- api: api can run cargo (probed)"), "{}", plan.prompt);
        assert!(plan.prompt.contains("- web: web can run cargo (probed)"), "{}", plan.prompt);
    }
    assert!(entries(&service, &id)
        .iter()
        .any(|entry| matches!(&entry.body, EntryBodyV1::User { action: UserActionV1::Released })));
}

#[test]
fn profile_facts_say_what_a_member_can_and_cannot_do() {
    let unattended = ExecutionProfileV1::unattended_engineering();
    let claude = readiness::profile_facts(ProviderV1::ClaudeCode, Some(&unattended));
    assert!(claude.iter().all(|fact| fact.basis == readiness::FactBasisV1::Configured));
    assert!(claude.iter().any(|fact| fact.text.contains("runs shell commands without asking, inside Claude Code's sandbox")));
    // LV: Claude Code still asks about inline programs, and a headless turn
    // declines them; the fact says so and how to avoid it.
    assert!(claude.iter().any(|fact| fact.text.contains("except those Claude Code still asks about, which are declined")
        && fact.text.contains("`python3 -c`")
        && fact.text.contains("put the program in a file and run the file")));
    assert!(claude.iter().any(|fact| fact.text.contains("may not: Bash(git push)")));
    let codex = readiness::profile_facts(ProviderV1::Codex, Some(&unattended));
    assert!(codex.iter().any(|fact| fact.text.contains("network off: cannot download packages")));
    assert!(codex.iter().any(|fact| fact.text.contains("auto-review (a model's judgement)")));
    // E01's Claude member: nothing passed, so it could not run commands.
    let ask = readiness::profile_facts(ProviderV1::ClaudeCode, None);
    assert!(ask[0].text.contains("declined"));
}

/// Live (ignored): the installed Codex and Claude Code answer readiness
/// without a model call. Run with `--ignored --nocapture`.
#[test]
#[ignore]
fn installed_agents_answer_readiness_without_a_model_call() {
    let mut natives = crate::native_agent::NativeAgentServiceV1::default();
    natives.add_installed_claude_code_conversation_for_test(&std::env::current_exe().unwrap());
    let folder = std::env::temp_dir().canonicalize().unwrap();
    for capability in [crate::native_agent::CODEX_CAPABILITY_ID, crate::native_agent::CLAUDE_CODE_CONVERSATION_CAPABILITY] {
        let probe = natives.readiness_probe(capability).expect("registered");
        let started = std::time::Instant::now();
        let checks = probe(&folder);
        println!("{capability} ({:?}):", started.elapsed());
        for check in &checks {
            println!("  {:?} {}: {}", check.ok, check.name, check.detail);
        }
        assert!(checks.iter().any(|check| check.name == "Signed in"), "{checks:?}");
    }
}

fn wait_on(on: &str, minutes: &str) -> String {
    format!("Blocked.\n\n```pastey-wait on={on}\nfor: the API contract\nuntil: {minutes}\n```\n")
}

fn condition(service: &CollaborationServiceV1, id: &str, alias: &str) -> MemberConditionV1 {
    service
        .view(id, idle)
        .unwrap()
        .summary
        .members
        .into_iter()
        .find(|member| member.member.alias == alias)
        .unwrap()
        .condition
}

/// Runs one turn of `alias` carrying what waits for it, ending with `text`.
fn turn(service: &mut CollaborationServiceV1, fixture: &FixtureV1, task: &str, alias: &str, text: &str) {
    let plans = service.plan_starts(free);
    let plan = plans.iter().find(|plan| plan.alias == alias).expect("a turn to start");
    service.started(plan, task).unwrap();
    let (provider, workspace) = if alias == "api" { (ProviderV1::Codex, &fixture.api) } else { (ProviderV1::ClaudeCode, &fixture.web) };
    service.turn_ended(&ended(task, provider, workspace, Some(text))).unwrap();
}

#[test]
fn a_declared_wait_yields_the_turn_and_ends_when_answered_or_at_its_deadline() {
    let fixture = FixtureV1::new("waits");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "api", "Start.").unwrap();
    turn(&mut service, &fixture, "t1", "api", &wait_on("web", "1h"));
    let waiting = |service: &CollaborationServiceV1, id: &str| {
        entries(service, id)
            .into_iter()
            .filter(|entry| matches!(entry.body, EntryBodyV1::Wait { .. }))
            .map(|entry| entry.status)
            .collect::<Vec<_>>()
    };
    assert_eq!(waiting(&service, &id), vec![Some(StatusV1::Pending)]);
    assert!(matches!(condition(&service, &id, "api"), MemberConditionV1::DependencyWait { ref on, .. } if on == "web"));
    // Waiting needs nobody, starts nothing, and web is told it is waited on.
    assert_eq!(service.needs_you_total(), 0);
    assert!(service.plan_starts(free).is_empty());
    service.user_message(&id, "web", "Go.").unwrap();
    let web = service.plan_starts(free);
    assert!(web[0].prompt.contains("- api waits for you: the API contract"), "{}", web[0].prompt);
    // web answers api: the wait ends and api's turn can start.
    turn(&mut service, &fixture, "t2", "web", &reply_to("api"));
    assert_eq!(waiting(&service, &id), vec![Some(StatusV1::Resolved)]);
    // web's answer waits for the user's approval (no grant here), as any
    // message between members does.
    assert_eq!(waiting_ids(&service, &id).len(), 1);
    assert!(matches!(condition(&service, &id, "api"), MemberConditionV1::Idle));

    // A deadline that passes with no answer ends the wait for the user,
    // starting no turn.
    let fixture = FixtureV1::new("waits-deadline");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "api", "Start.").unwrap();
    turn(&mut service, &fixture, "t1", "api", &wait_on("web", "30m"));
    service.settle_waits(crate::storage::now_ts() + 10 * 60).unwrap();
    assert_eq!(waiting(&service, &id), vec![Some(StatusV1::Pending)], "not yet");
    service.settle_waits(crate::storage::now_ts() + 31 * 60).unwrap();
    assert_eq!(waiting(&service, &id), vec![Some(StatusV1::Expired)]);
    assert!(entries(&service, &id).iter().any(|entry| entry.needs_user()
        && matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("deadline passed"))));
    assert!(service.plan_starts(free).is_empty());
}

#[test]
fn members_waiting_on_each_other_are_flagged_at_once() {
    let fixture = FixtureV1::new("wait-cycle");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "api", "Start.").unwrap();
    service.user_message(&id, "web", "Start.").unwrap();
    turn(&mut service, &fixture, "t1", "api", &wait_on("web", "2h"));
    turn(&mut service, &fixture, "t2", "web", &wait_on("api", "2h"));
    let cycle: Vec<EntryV1> = entries(&service, &id)
        .into_iter()
        .filter(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("wait on each other")))
        .collect();
    assert_eq!(cycle.len(), 1);
    assert!(cycle[0].needs_user());
    assert!(matches!(&cycle[0].body, EntryBodyV1::Attention { text } if text.contains("web → api → web")));
    // X4: a turn that tells the member waiting on it, then waits on that
    // member, closes no cycle: its message ends the other's wait and starts
    // its next turn.
    let fixture = FixtureV1::new("wait-answered");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "api", "Start.").unwrap();
    service.user_message(&id, "web", "Start.").unwrap();
    turn(&mut service, &fixture, "t1", "web", &wait_on("api", "2h"));
    let answer = format!("t1 is done.\n\n```pastey-message to=web\nsubject: t1 done\n\nHere it is.\n```\n\n{}", wait_on("web", "2h").trim_start_matches("Blocked.\n\n"));
    turn(&mut service, &fixture, "t2", "api", &answer);
    assert!(
        !entries(&service, &id).iter().any(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("wait on each other"))),
        "no cycle: web's wait was answered in the same turn"
    );
    assert!(entries(&service, &id).iter().any(|entry| matches!(&entry.body, EntryBodyV1::Wait { on, .. } if on == "api")
        && entry.status == Some(StatusV1::Resolved)), "web's wait on api ended with api's message");
    // A wait on the user needs the user, and the user's message ends it.
    let fixture = FixtureV1::new("wait-user");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "api", "Start.").unwrap();
    turn(&mut service, &fixture, "t1", "api", &wait_on("user", "2h"));
    assert_eq!(service.needs_you_total(), 1);
    service.user_message(&id, "api", "Use cursors.").unwrap();
    assert_eq!(service.needs_you_total(), 0);
}

#[test]
fn automatic_turns_without_progress_pause_the_collaboration_for_its_user() {
    let fixture = FixtureV1::new("no-progress");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "api", 20, 24, crate::storage::now_ts()).unwrap();
    service.set_grant(&id, "web", 20, 24, crate::storage::now_ts()).unwrap();
    service.user_message(&id, "api", "Start.").unwrap();
    // Messages only: no file changed, no stage recorded.
    let chatter = |to: &str| format!("Thoughts.\n\n```pastey-message to={}\nsubject: more\n\nWhat do you think?\n```\n", if to == "api" { "web" } else { "api" });
    let ran = run_until_quiet(
        &mut service,
        &[("api", ProviderV1::Codex, fixture.api.clone()), ("web", ProviderV1::ClaudeCode, fixture.web.clone())],
        chatter,
    );
    let automatic = ran.iter().filter(|plan| plan.automatic).count();
    assert_eq!(automatic, NO_PROGRESS_LIMIT as usize, "the hop limit or budget did not stop it first");
    assert_eq!(service.view(&id, idle).unwrap().summary.state, CollaborationStateV1::Paused);
    assert!(entries(&service, &id).iter().any(|entry| entry.needs_user()
        && matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("changed no file"))));
    // The user looks and resumes: counted afresh.
    service.set_state(&id, CollaborationStateV1::Active).unwrap();
    assert_eq!(service.item(&id).unwrap().record.no_progress, 0);
}

#[test]
fn the_watchdog_tells_a_provider_failure_and_an_unknown_outcome_apart() {
    let fixture = FixtureV1::new("conditions");
    let (mut service, id) = service_with(&fixture);
    assert!(matches!(condition(&service, &id, "web"), MemberConditionV1::Idle));
    service.user_message(&id, "web", "Do it.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t1").unwrap();
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Failed,
            code: Some("native_agent_failed".into()),
            output: None,
            ..ended("t1", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    assert!(matches!(condition(&service, &id, "web"), MemberConditionV1::ProviderFailure));
    service.resume_member(&id, "web").unwrap();
    service.user_message(&id, "web", "Again.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t2").unwrap();
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Interrupted,
            code: Some("native_agent_outcome_unknown".into()),
            output: None,
            ..ended("t2", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    assert!(matches!(condition(&service, &id, "web"), MemberConditionV1::OutcomeUnknown));
    // Running and quiet is working, not failed.
    let quiet = |_: &Path| MemberRuntimeV1 {
        busy: true,
        unresolved: None,
        live: Some(crate::native_agent::RunningTurnV1 {
            task_id: "t3".into(),
            capability_id: CODEX_CAPABILITY_ID.into(),
            activity: Some({
                let mut activity = crate::native_agent::TaskActivityV1::new(crate::storage::now_ts() - 45 * 60);
                activity.last_at = crate::storage::now_ts() - 40 * 60;
                activity
            }),
            awaiting_decision: false,
            decisions: Vec::new(),
        }),
    };
    let view = service.view(&id, quiet).unwrap();
    let api = view.summary.members.iter().find(|member| member.member.alias == "api").unwrap();
    assert!(matches!(api.condition, MemberConditionV1::Working { quiet_minutes: Some(40) }), "{:?}", api.condition);
}

#[test]
fn preferences_reach_each_member_once_per_version_and_grant_nothing() {
    let fixture = FixtureV1::new("preferences");
    let paths = fixture.paths();
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    let id = service.create_released("orders-v2", "Mobile support", fixture.members()).unwrap();
    let saved = service
        .set_preferences(preferences::PreferencesInputV1 {
            restrictions: "Never push or publish.".into(),
            delegated: "Build-system changes.".into(),
            preferences: "iOS before Android.".into(),
            decisions: String::new(),
        })
        .unwrap();
    assert_eq!(saved.version, 1);
    service.set_preferences_note(&id, "Keep the desktop UI unchanged.").unwrap();
    // The first turn carries them in full.
    service.user_message(&id, "web", "Start.").unwrap();
    let plans = service.plan_starts(free);
    assert!(plans[0].prompt.contains("iOS before Android."), "{}", plans[0].prompt);
    assert!(plans[0].prompt.contains("Keep the desktop UI unchanged."));
    assert!(plans[0].prompt.contains("They grant no permission"));
    assert!(plans[0].execution.is_none(), "preferences create no execution profile");
    service.started(&plans[0], "t1").unwrap();
    service.turn_ended(&ended("t1", ProviderV1::ClaudeCode, &fixture.web, None)).unwrap();
    // The next turn does not repeat them.
    service.user_message(&id, "web", "Next.").unwrap();
    let plans = service.plan_starts(free);
    assert!(!plans[0].prompt.contains("iOS before Android."), "{}", plans[0].prompt);
    service.started(&plans[0], "t2").unwrap();
    service.turn_ended(&ended("t2", ProviderV1::ClaudeCode, &fixture.web, None)).unwrap();
    // A new version reaches it again; versions survive a restart.
    let next = service
        .set_preferences(preferences::PreferencesInputV1 { preferences: "Android first.".into(), ..Default::default() })
        .unwrap();
    assert_eq!(next.version, 2);
    service.user_message(&id, "web", "Again.").unwrap();
    assert!(service.plan_starts(free)[0].prompt.contains("Android first."));
    assert_eq!(CollaborationServiceV1::new(Some(paths)).unwrap().preferences().unwrap().version, 2);
    assert!(service
        .set_preferences(preferences::PreferencesInputV1 { restrictions: "x".repeat(preferences::MAX_SECTION_CHARS + 1), ..Default::default() })
        .is_err());
}

#[test]
fn the_note_reaches_each_member_once_per_version_and_again_after_a_turn_that_never_ran_or_compacted() {
    const FULL: &str = "[End of Maris note]";
    const REMINDER: &str = "The Maris note you were given earlier still holds";
    let fixture = FixtureV1::new("note-once");
    let mut service = CollaborationServiceV1::new(Some(fixture.paths())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    let turn = |service: &mut CollaborationServiceV1, task: &str| {
        service.user_message(&id, "web", "Go on.").unwrap();
        let plans = service.plan_starts(free);
        service.started(&plans[0], task).unwrap();
        service.turn_ended(&ended(task, ProviderV1::ClaudeCode, &fixture.web, None)).unwrap();
        plans[0].prompt.clone()
    };
    // The first turn carries the note in full; the next only the reminder,
    // which still names the members and the blocks.
    let first = turn(&mut service, "t1");
    assert!(first.contains(FULL) && !first.contains(REMINDER), "{first}");
    let second = turn(&mut service, "t2");
    assert!(!second.contains(FULL) && second.contains(REMINDER), "{second}");
    assert!(second.contains("you are \"web\"; members: api, web, user"), "{second}");
    assert!(second.contains("pastey-message to=<member>") && second.contains("pastey-summary"));
    assert!(second.contains("add a summary when this turn finished a stage") && second.contains("at most 4 KiB each"), "{second}");
    assert!(first.contains("A message body is at most 4 KiB and a summary at most 2 KiB"), "{first}");
    assert!(second.len() + 1200 < first.len(), "the reminder is much shorter: {} vs {}", second.len(), first.len());
    // A turn the user types in the member's conversation gets the reminder too.
    let typed = service.turn_context(ProviderV1::ClaudeCode, &fixture.web, "Hi").unwrap();
    assert!(typed.contains(REMINDER) && !typed.contains(FULL), "{typed}");
    // What it saw survives a restart.
    let mut service = CollaborationServiceV1::new(Some(fixture.paths())).unwrap();
    assert!(turn(&mut service, "t3").contains(REMINDER));
    // A change to the note (a role here) is a new version, sent in full once.
    service.set_role(&id, "api", "owns api/ and the schema").unwrap();
    let changed = turn(&mut service, "t4");
    assert!(changed.contains(FULL) && changed.contains("owns api/ and the schema"), "{changed}");
    assert!(turn(&mut service, "t5").contains(REMINDER));
    // A turn that failed before doing anything may never have reached the
    // session: the next turn carries the note in full again.
    service.user_message(&id, "web", "Go on.").unwrap();
    let plans = service.plan_starts(free);
    assert!(plans[0].prompt.contains(REMINDER));
    service.started(&plans[0], "t6").unwrap();
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Failed,
            code: Some("native_agent_failed".into()),
            ..ended("t6", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    assert!(member(&service, &id, "web").note_seen.is_empty());
    service.resume_member(&id, "web").unwrap();
    assert!(turn(&mut service, "t7").contains(FULL));
    assert!(turn(&mut service, "t8").contains(REMINDER));
    // A turn whose harness compacted the session's context: the note may
    // survive only in the Agent's own summary, so the next turn carries it
    // in full again.
    service.user_message(&id, "web", "Go on.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t9").unwrap();
    let mut activity = TaskActivityV1::new(0);
    activity.apply(NativeActivityV1::Started { id: "a".into(), label: "Read".into(), command: false }, None);
    activity.apply(NativeActivityV1::Compacted, None);
    service
        .turn_ended(&TurnEndedV1 { activity: Some(activity), ..ended("t9", ProviderV1::ClaudeCode, &fixture.web, None) })
        .unwrap();
    assert!(!member(&service, &id, "web").paused, "a compaction is no failure");
    assert!(turn(&mut service, "t10").contains(FULL));
    assert!(turn(&mut service, "t11").contains(REMINDER));
}

fn plan_first(fixture: &FixtureV1) -> (CollaborationServiceV1, String) {
    plan_first_with(fixture.members())
}

/// Plan-first with both members in one folder (api's): their claims can
/// collide, unlike claims in separate folders.
fn plan_first_shared(fixture: &FixtureV1) -> (CollaborationServiceV1, String) {
    let mut members = fixture.members();
    members[1].workspace = fixture.api.to_string_lossy().into();
    plan_first_with(members)
}

fn plan_first_with(members: Vec<MemberInputV1>) -> (CollaborationServiceV1, String) {
    let mut service = CollaborationServiceV1::new(None).unwrap();
    let id = service.create("mobile", "Investigate, design, and implement mobile support", members).unwrap();
    let ready = |alias: &str| readiness::MemberReadinessV1 { alias: alias.into(), provider: ProviderV1::Codex, ready: true, checks: Vec::new(), facts: Vec::new() };
    service.release(&id, &[ready("api"), ready("web")], true).unwrap();
    // Both may edit (so a plan's file claims are authorised).
    service.set_execution_default(Some(ExecutionProfileV1::unattended_engineering()), true).unwrap();
    service.set_grant(&id, "api", 20, 24, crate::storage::now_ts()).unwrap();
    service.set_grant(&id, "web", 20, 24, crate::storage::now_ts()).unwrap();
    (service, id)
}

const PROPOSAL: &str = "```pastey-plan\nunderstanding: a phone is a Bridge peer\ntask split: Split the crate | owner=api | paths=src-tauri/** | deliver=lib crate\ntask ui: Phone layout | owner=web | paths=src/** | after=split\nintegration: web merges api's branch\n```\n";

#[test]
fn members_plan_read_only_converge_on_one_valid_plan_and_then_implement() {
    let fixture = FixtureV1::new("plan-first");
    let (mut service, id) = plan_first(&fixture);
    service.user_message(&id, "api", "Investigate, design, and implement mobile support.").unwrap();
    service.user_message(&id, "web", "Investigate, design, and implement mobile support.").unwrap();
    let plans = service.plan_starts(free);
    assert_eq!(plans.len(), 2);
    for plan in &plans {
        let execution = plan.execution.as_ref().unwrap();
        // Planning turns run in each Agent's own read-only mode, deny rules kept.
        assert_eq!(execution.claude.permission_mode.as_deref(), Some("plan"));
        assert_eq!(execution.codex.sandbox.as_deref(), Some("read-only"));
        assert!(execution.claude.deny.iter().any(|rule| rule.contains("git push")));
        assert!(plan.prompt.contains("[Planning phase"), "{}", plan.prompt);
    }
    // api proposes; web reads only so far.
    service.started(&plans[0], "p1").unwrap();
    service.started(&plans[1], "p2").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(PROPOSAL))).unwrap();
    service.turn_ended(&ended("p2", ProviderV1::ClaudeCode, &fixture.web, Some("Reading."))).unwrap();
    assert_eq!(service.item(&id).unwrap().record.phase, PhaseV1::Planning, "one acceptance is not agreement");
    // web is told about r1 and accepts it: converged, adopted.
    let next = service.plan_starts(free);
    let web = next.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("Plan proposal r1 from api"), "{}", web.prompt);
    service.started(web, "p3").unwrap();
    service.turn_ended(&ended("p3", ProviderV1::ClaudeCode, &fixture.web, Some("Agreed.\n\n```pastey-plan accept=r1\n```\n"))).unwrap();
    let record = &service.item(&id).unwrap().record;
    assert_eq!((record.phase, record.adopted), (PhaseV1::Implementing, Some(1)));
    // Implementation turns: normal execution again, each told its commitments.
    let implementing = service.plan_starts(free);
    let api = implementing.iter().find(|plan| plan.alias == "api").unwrap();
    assert_eq!(api.execution.as_ref().unwrap().codex.sandbox.as_deref(), Some("workspace-write"));
    assert!(api.prompt.contains("Your commitments: split"), "{}", api.prompt);
    assert!(api.prompt.contains("Ready to start now: split"), "{}", api.prompt);
    let web = implementing.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("Ready to start now: none"), "{}", web.prompt);
    // api finishes split: web is told its task is ready.
    service.started(api, "i1").unwrap();
    service
        .turn_ended(&ended("i1", ProviderV1::Codex, &fixture.api, Some("Done.\n\n```pastey-plan\ndone: split artifact=exp/api@0123456789abcdef\n```\n")))
        .unwrap();
    let ready: Vec<EntryV1> = entries(&service, &id)
        .into_iter()
        .filter(|entry| matches!(&entry.body, EntryBodyV1::Message { from, subject, to, .. } if from == PASTEY_ALIAS && subject == "Ready: task ui" && to == "web"))
        .collect();
    assert_eq!(ready.len(), 1);
    // The commit was checked (this folder is no repository: not found).
    assert!(entries(&service, &id).iter().any(|entry| matches!(&entry.body,
        EntryBodyV1::PlanProgress { verified, .. } if verified.iter().any(|line| line.contains("0123456789abcdef")))));
}

#[test]
fn a_refused_message_wakes_its_author_once_so_a_waiting_member_is_not_stranded() {
    // P04: api waits on web; web's answer is over the message bound.
    let fixture = FixtureV1::new("refused-wakes");
    let (mut service, id) = service_with(&fixture);
    service.set_grant(&id, "web", 5, HOURS, now()).unwrap();
    service
        .turn_ended(&ended("a1", ProviderV1::Codex, &fixture.api, Some("Need it.\n\n```pastey-message to=web\nsubject: Send the source\n\nPlease send it.\n```\n\n```pastey-wait on=web\nfor: the source\nuntil: 1h\n```\n")))
        .unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "w1").unwrap();
    let oversized = format!("Here.\n\n```pastey-message to=api\nsubject: Source\n\n{}\n```\n", "x".repeat(MAX_MESSAGE_BODY_BYTES + 200));
    service.turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some(&oversized))).unwrap();
    // Nothing reached api; web is told at once, in an automatic turn.
    let plans = service.plan_starts(free);
    assert_eq!(plans.len(), 1, "{plans:?}");
    assert_eq!(plans[0].alias, "web");
    assert!(plans[0].automatic);
    assert!(plans[0].prompt.contains("Not taken: blocks of your last reply"), "{}", plans[0].prompt);
    assert!(plans[0].prompt.contains("over 4096") && plans[0].prompt.contains("Correct it and send it again"), "{}", plans[0].prompt);
    assert!(plans[0].prompt.contains("api waits for you: the source"), "{}", plans[0].prompt);
    // A second refusal in the turn that notice started wakes nobody again.
    service.started(&plans[0], "w2").unwrap();
    service.turn_ended(&ended("w2", ProviderV1::ClaudeCode, &fixture.web, Some(&oversized))).unwrap();
    assert!(service.plan_starts(free).is_empty());
    // Every refusal still reaches the user as before.
    let refusals = entries(&service, &id)
        .iter()
        .filter(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("did not take a block from web")))
        .count();
    assert_eq!(refusals, 2);
}

#[test]
fn the_plan_sections_instructions_and_an_unchanged_plan_are_sent_once() {
    const PLAN_RULES: &str = "task <id>: <what> | owner=<member>";
    const PLAN_REMINDER: &str = "Propose or accept with a ```pastey-plan``` block, as described earlier.";
    const WORK_RULES: &str = "owners of tasks that depend on yours are told";
    const WORK_REMINDER: &str = "lines, as described earlier.";
    let fixture = FixtureV1::new("plan-once");
    let (mut service, id) = plan_first(&fixture);
    let web_turn = |service: &mut CollaborationServiceV1, task: &str, reply: &str| {
        service.user_message(&id, "web", "Go on.").unwrap();
        let plans = service.plan_starts(free);
        let plan = plans.iter().find(|plan| plan.alias == "web").unwrap().clone();
        service.started(&plan, task).unwrap();
        service.turn_ended(&ended(task, ProviderV1::ClaudeCode, &fixture.web, Some(reply))).unwrap();
        plan.prompt
    };
    // api proposes r1 on its first turn.
    service.user_message(&id, "api", "Plan.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "a1").unwrap();
    service.turn_ended(&ended("a1", ProviderV1::Codex, &fixture.api, Some(PROPOSAL))).unwrap();
    // web's first planning turn: the instructions and r1 in full.
    let first = web_turn(&mut service, "w1", "Reading.");
    assert!(first.contains(PLAN_RULES) && first.contains("Stances:"), "{first}");
    assert!(first.contains("You have 3 of 3 planning turns left."));
    // Its second: the instructions once more only as a line, r1 unchanged.
    let second = web_turn(&mut service, "w2", "Still reading.");
    assert!(!second.contains(PLAN_RULES) && second.contains(PLAN_REMINDER), "{second}");
    assert!(second.contains("You have 2 of 3 planning turns left."));
    assert!(!second.contains("Stances:") && second.contains("The latest proposal r1, Maris's checks and every stance are unchanged"), "{second}");
    // Nothing changed since: the same line again; web accepts r1.
    let third = web_turn(&mut service, "w3", "```pastey-plan accept=r1\n```\n");
    assert!(third.contains(PLAN_REMINDER) && third.contains("every stance are unchanged"), "{third}");
    let record = &service.item(&id).unwrap().record;
    assert_eq!((record.phase, record.adopted), (PhaseV1::Implementing, Some(1)));
    // Implementation: the new phase's instructions and the shared plan in
    // full, then only lines saying they are unchanged; commitments every time.
    let work = web_turn(&mut service, "w4", "Waiting for split.");
    assert!(work.contains(WORK_RULES) && work.contains("Shared plan r1"), "{work}");
    assert!(work.contains("Your commitments: ui."));
    let again = web_turn(&mut service, "w5", "Still waiting.");
    assert!(!again.contains(WORK_RULES) && again.contains(WORK_REMINDER), "{again}");
    assert!(again.contains("The shared plan r1 and its progress are unchanged") && again.contains("Your commitments: ui."), "{again}");
    // A turn that never ran clears what web had: the next carries it all.
    service.user_message(&id, "web", "Go on.").unwrap();
    let plans = service.plan_starts(free);
    let plan = plans.iter().find(|plan| plan.alias == "web").unwrap().clone();
    service.started(&plan, "w6").unwrap();
    service
        .turn_ended(&TurnEndedV1 {
            state: NativeAgentTaskStateV1::Failed,
            code: Some("native_agent_failed".into()),
            ..ended("w6", ProviderV1::ClaudeCode, &fixture.web, None)
        })
        .unwrap();
    service.resume_member(&id, "web").unwrap();
    let full = web_turn(&mut service, "w7", "Waiting.");
    assert!(full.contains(WORK_RULES) && full.contains("Shared plan r1"), "{full}");
}

#[test]
fn a_plan_that_does_not_converge_pauses_and_conflicting_work_is_never_released() {
    let fixture = FixtureV1::new("plan-stuck");
    let (mut service, id) = plan_first_shared(&fixture);
    service.user_message(&id, "api", "Go.").unwrap();
    // Overlapping claims: both want src/**.
    let overlapping = PROPOSAL.replace("paths=src-tauri/**", "paths=src/**");
    let mut round = 0;
    while service.item(&id).unwrap().record.state == CollaborationStateV1::Active {
        let plans = service.plan_starts(free);
        assert!(!plans.is_empty(), "stalled without pausing");
        for plan in plans {
            round += 1;
            let task = format!("r{round}");
            service.started(&plan, &task).unwrap();
            let (provider, workspace) = if plan.alias == "api" { (ProviderV1::Codex, &fixture.api) } else { (ProviderV1::ClaudeCode, &fixture.api) };
            // Everyone even accepts the latest: problems keep it from adoption.
            let reply = if plan.alias == "api" { overlapping.clone() } else { "```pastey-plan accept=r1\n```\n".to_owned() };
            service.turn_ended(&ended(&task, provider, workspace, Some(&reply))).unwrap();
            assert_ne!(service.item(&id).unwrap().record.phase, PhaseV1::Implementing);
        }
        assert!(round < 20);
    }
    assert_eq!(service.item(&id).unwrap().record.state, CollaborationStateV1::Paused);
    assert!(entries(&service, &id).iter().any(|entry| entry.needs_user()
        && matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("did not converge") && text.contains("both claim"))));
    // The user may adopt only a revision without problems.
    assert!(service.adopt_by_user(&id, 1).is_err());
}

#[test]
fn the_user_may_adopt_a_valid_revision_and_claimed_files_crossed_are_flagged() {
    let fixture = FixtureV1::new("plan-adopt");
    let (mut service, id) = plan_first_shared(&fixture);
    service.user_message(&id, "api", "Go.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "p1").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(PROPOSAL))).unwrap();
    service.adopt_by_user(&id, 1).unwrap();
    assert!(entries(&service, &id).iter().any(|entry| entry.basis == BasisV1::User
        && matches!(entry.body, EntryBodyV1::PlanAdopted { revision: 1, by_user: true, .. })));
    // web edits a file api's task claims: flagged, not reverted.
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    service.started(web, "i1").unwrap();
    let mut activity = crate::native_agent::TaskActivityV1::new(crate::storage::now_ts());
    activity.files = vec!["src-tauri/src/lib.rs".into(), "src/app.tsx".into()];
    activity.files_changed = 2;
    service
        .turn_ended(&TurnEndedV1 { activity: Some(activity), ..ended("i1", ProviderV1::ClaudeCode, &fixture.api, Some("Done.")) })
        .unwrap();
    assert!(entries(&service, &id).iter().any(|entry| entry.needs_user()
        && matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("src-tauri/src/lib.rs (claimed by api's task split)") && !text.contains("src/app.tsx"))));
}

#[test]
fn each_new_item_that_needs_the_user_is_notified_once() {
    let fixture = FixtureV1::new("notify");
    let (mut service, id) = service_with(&fixture);
    // What already needed the user when Pastey started is not re-announced.
    service.user_message(&id, "web", "Do it.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t1").unwrap();
    service.turn_ended(&ended("t1", ProviderV1::ClaudeCode, &fixture.web, Some(&reply_to("user")))).unwrap();
    assert!(service.take_new(service.needs_you_items(idle)).is_empty(), "seeded");
    // A new question from a member, and a native approval, are each told once.
    service.user_message(&id, "api", "Do it.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "t2").unwrap();
    service.turn_ended(&ended("t2", ProviderV1::Codex, &fixture.api, Some(&reply_to("user")))).unwrap();
    let fresh = service.take_new(service.needs_you_items(waiting_on_approval));
    let kinds: Vec<&str> = fresh.iter().map(|item| item.kind).collect();
    assert!(kinds.contains(&"question"), "{kinds:?}");
    assert!(kinds.contains(&"approval"), "{kinds:?}");
    assert!(service.take_new(service.needs_you_items(waiting_on_approval)).is_empty(), "told once");
    // Settings: a program must be named by its full path.
    assert!(service.set_notification_settings(notify::NotificationSettingsV1 { command: vec!["notify.sh".into()], ..Default::default() }).is_err());
}

#[test]
fn codex_network_is_on_only_in_folders_the_user_allowed() {
    let fixture = FixtureV1::new("network-folders");
    let paths = fixture.paths();
    let mut service = CollaborationServiceV1::new(Some(paths.clone())).unwrap();
    let id = service.create_released("mobile", "", fixture.members()).unwrap();
    service.set_execution_default(Some(ExecutionProfileV1::unattended_engineering()), true).unwrap();
    let api_network = |service: &mut CollaborationServiceV1| {
        service.user_message(&id, "api", "Go.").ok();
        service.plan_starts(free).into_iter().find(|plan| plan.alias == "api").unwrap().execution.unwrap().codex.network_access
    };
    // The preset keeps it off.
    assert!(!api_network(&mut service));
    // A grant needs consent, and not the home folder or the root.
    assert!(service.set_codex_network_folder(&fixture.api.to_string_lossy(), true, false).is_err());
    assert!(service.set_codex_network_folder("/", true, true).is_err());
    // A grant on a folder above the member's counts for it, not for web.
    service.set_codex_network_folder(&fixture.root.to_string_lossy(), true, true).unwrap();
    assert!(api_network(&mut service));
    let view = service.view(&id, idle).unwrap();
    let api = view.summary.members.iter().find(|member| member.member.alias == "api").unwrap();
    assert!(api.effective_execution.lines.iter().any(|line| line.contains("Network on: you allowed Codex")));
    let web = view.summary.members.iter().find(|member| member.member.alias == "web").unwrap();
    assert!(!web.effective_execution.lines.iter().any(|line| line.contains("Network on")), "Claude Code keeps its own host list");
    // It survives a restart; withdrawing it turns it off.
    assert_eq!(CollaborationServiceV1::new(Some(paths)).unwrap().codex_network_folders().len(), 1);
    service.set_codex_network_folder(&fixture.root.to_string_lossy(), false, false).unwrap();
    assert!(!api_network(&mut service));
    // Asking (no profile) passes nothing, so no grant can add network.
    service.set_codex_network_folder(&fixture.api.to_string_lossy(), true, true).unwrap();
    service.set_execution(&id, None, choice("ask", None, false)).unwrap();
    service.user_message(&id, "api", "Again.").unwrap();
    assert!(service.plan_starts(free).into_iter().find(|plan| plan.alias == "api").unwrap().execution.is_none());
}

#[test]
fn claims_in_separate_folders_never_cross_and_a_refused_plan_block_reaches_its_author() {
    // P02: two clones each wrote their own results/ledger.jsonl and were
    // flagged; and claude's refused plan block was never repaired.
    let fixture = FixtureV1::new("plan-folders");
    let (mut service, id) = plan_first(&fixture);
    service.user_message(&id, "api", "Go.").unwrap();
    service.user_message(&id, "web", "Go.").unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    service.started(web, "w1").unwrap();
    let refused = "```pastey-plan\ntask A: Gadgets | owner=web | paths=/Users/me/web/work\n```\n";
    service.turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some(refused))).unwrap();
    let api = plans.iter().find(|plan| plan.alias == "api").unwrap();
    service.started(api, "a1").unwrap();
    let ledger = "```pastey-plan\ntask s: Schedule | owner=api | paths=work/api/**,results/ledger.jsonl\ntask g: Gadgets | owner=web | paths=work/web/**,results/ledger.jsonl\n```\n";
    service.turn_ended(&ended("a1", ProviderV1::Codex, &fixture.api, Some(ledger))).unwrap();
    assert!(entries(&service, &id).iter().any(|entry| matches!(&entry.body,
        EntryBodyV1::PlanProposed { revision: 1, problems, .. } if problems.is_empty())), "separate folders: no overlap");
    // web's next prompt says what of its last reply was not taken, and why.
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("- your last reply: Maris did not take a plan block: task A claims \"/Users/me/web/work\": paths are relative to the owner's own folder. Nothing in that block reached anyone"), "{}", web.prompt);
    service.started(web, "w2").unwrap();
    service.turn_ended(&ended("w2", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r1\n```\n"))).unwrap();
    assert_eq!(service.item(&id).unwrap().record.phase, PhaseV1::Implementing);
    // Implementing: web writes its own ledger, which api's task also names.
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(!web.prompt.contains("your last reply"), "told once: {}", web.prompt);
    service.started(web, "w3").unwrap();
    let mut activity = crate::native_agent::TaskActivityV1::new(crate::storage::now_ts());
    activity.files = vec!["results/ledger.jsonl".into()];
    activity.files_changed = 1;
    service
        .turn_ended(&TurnEndedV1 { activity: Some(activity), ..ended("w3", ProviderV1::ClaudeCode, &fixture.web, Some("Done.")) })
        .unwrap();
    assert!(!entries(&service, &id).iter().any(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("another member's task claims"))));
}


#[test]
fn a_grant_counts_only_implementation_turns_and_a_stale_acceptance_reaches_only_its_author() {
    // P01–P03: planning turns and the adoption notice used the grant meant
    // for implementation; a turn begun while planning accepted after the
    // plan was adopted.
    let fixture = FixtureV1::new("plan-grant");
    let (mut service, id) = plan_first(&fixture);
    let now = crate::storage::now_ts();
    service.set_grant(&id, "api", 1, 24, now).unwrap();
    service.set_grant(&id, "web", 1, 24, now).unwrap();
    let used = |service: &CollaborationServiceV1, alias: &str| service.item(&id).unwrap().member(alias).unwrap().grant.as_ref().unwrap().used;
    service.user_message(&id, "api", "Go.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "p1").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(PROPOSAL))).unwrap();
    // web's automatic planning turn needs the grant but uses none of it.
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.automatic);
    service.started(web, "p2").unwrap();
    assert_eq!(used(&service, "web"), 0);
    service.turn_ended(&ended("p2", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r1\n```\n"))).unwrap();
    assert_eq!(service.item(&id).unwrap().record.phase, PhaseV1::Implementing);
    // The first implementation turn (the adoption notice) is counted.
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    service.started(web, "i1").unwrap();
    assert_eq!(used(&service, "web"), 1);
    // A stale acceptance of another revision is not taken, needs nobody,
    // and its author is told once.
    service.turn_ended(&ended("i1", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r2\n```\n"))).unwrap();
    let all = entries(&service, &id);
    let told = all.iter().find(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("r1 is already the shared plan"))).unwrap();
    assert!(!told.needs_user());
    assert_eq!(service.item(&id).unwrap().member("web").unwrap().stance, Some(1));
    // Accepting the shared plan again records nothing.
    let plans = service.plan_starts(free);
    let api = plans.iter().find(|plan| plan.alias == "api").unwrap();
    service.started(api, "i2").unwrap();
    service.turn_ended(&ended("i2", ProviderV1::Codex, &fixture.api, Some("```pastey-plan accept=r1\n```\n"))).unwrap();
    let accepted = entries(&service, &id).iter().filter(|entry| matches!(entry.body, EntryBodyV1::PlanAccepted { .. })).count();
    assert_eq!(accepted, 1, "only web's acceptance before adoption");
    service.user_message(&id, "web", "Next.").unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("- your last reply: Maris did not take a plan acceptance: r1 is already the shared plan"), "{}", web.prompt);
}

#[test]
fn a_refusal_recorded_under_the_old_product_name_still_reaches_its_author() {
    assert_eq!(
        refused_block("Pastey did not take a plan block from web: r1 is already the shared plan").as_deref(),
        Some("Maris did not take a plan block from web: r1 is already the shared plan"),
    );
    assert_eq!(
        refused_block("Maris did not take a wait from web: x").as_deref(),
        Some("Maris did not take a wait from web: x"),
    );
    assert_eq!(refused_block("web's turn failed"), None);
}

#[test]
fn refused_approvals_and_unverified_deliverables_reach_the_user_without_widening_anything() {
    // P06: claude's `git add … && git commit …` needed an approval nobody
    // could give in a headless turn; it then reported its task done as
    // "uncommitted", and nothing told the user.
    let fixture = FixtureV1::new("refused-approval");
    let (mut service, id) = plan_first(&fixture);
    service.user_message(&id, "api", "Plan.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "p1").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(PROPOSAL))).unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    service.started(web, "p2").unwrap();
    service.turn_ended(&ended("p2", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r1\n```\n"))).unwrap();
    let plans = service.plan_starts(free);
    let api = plans.iter().find(|plan| plan.alias == "api").unwrap().clone();
    let execution_before = api.execution.clone();
    service.started(&api, "i1").unwrap();
    let mut activity = TaskActivityV1::new(0);
    activity.apply(NativeActivityV1::Started { id: "c".into(), label: "verify".into(), command: true }, None);
    activity.apply(NativeActivityV1::Finished { id: "c".into(), failed: false }, None);
    activity.apply(NativeActivityV1::Denied { label: format!("git -C {} add work", fixture.api.display()) }, None);
    activity.apply(NativeActivityV1::Denied { label: "git commit -qm \"split\"".into() }, None);
    let reply = "Split done.\n\n```pastey-plan\ndone: split artifact=working-tree@uncommitted (commit not permitted)\n```\n";
    service
        .turn_ended(&TurnEndedV1 { activity: Some(activity), ..ended("i1", ProviderV1::Codex, &fixture.api, Some(reply)) })
        .unwrap();
    let attentions = |service: &CollaborationServiceV1| -> Vec<String> {
        entries(service, &id)
            .into_iter()
            .filter_map(|entry| match (entry.body, entry.status) {
                (EntryBodyV1::Attention { text }, Some(StatusV1::Open)) => Some(text),
                _ => None,
            })
            .collect()
    };
    let shown = attentions(&service);
    // The refusal, with what was refused (paths inside the folder hidden).
    let refused = shown.iter().find(|text| text.starts_with("api's harness refused 2 actions")).expect("refusal shown");
    assert!(refused.contains("`git commit -qm \"split\"`") && !refused.contains(&*fixture.api.to_string_lossy()), "{refused}");
    assert!(refused.contains("Maris neither answers approvals nor widens permissions"), "{refused}");
    // The turn keeps the count; the member is not paused for it.
    assert!(entries(&service, &id).iter().any(|entry| matches!(&entry.body,
        EntryBodyV1::Turn { activity: Some(activity), .. } if activity.denied == 2)));
    assert!(!member(&service, &id, "api").paused);
    // The task done without a deliverable Maris can find: told once.
    let unverified = |shown: &[String]| shown.iter().filter(|text| text.starts_with("api reported task split done, but its deliverable is unverified")).count();
    assert_eq!(unverified(&shown), 1, "{shown:?}");
    assert!(shown.iter().any(|text| text.contains("is not a commit id")), "{shown:?}");
    // Reported again: no second notice. A refusal-free turn adds no refusal.
    service.user_message(&id, "api", "Go on.").unwrap();
    let plans = service.plan_starts(free);
    let api = plans.iter().find(|plan| plan.alias == "api").unwrap().clone();
    // Nothing about the member's permissions changed.
    assert_eq!(api.execution, execution_before);
    service.started(&api, "i2").unwrap();
    service.turn_ended(&ended("i2", ProviderV1::Codex, &fixture.api, Some(reply))).unwrap();
    let shown = attentions(&service);
    assert_eq!(unverified(&shown), 1, "{shown:?}");
    assert_eq!(shown.iter().filter(|text| text.contains("harness refused")).count(), 1);
}

#[test]
fn acts_published_through_the_tools_reach_the_journal_exactly_as_the_same_blocks_do() {
    // Two collaborations, the same turn: one publishes with blocks, the
    // other with calls to Maris's tools (as the harness reports them).
    let blocks = TO_WEB.to_owned();
    let calls = vec![
        ("message".to_owned(), serde_json::json!({"to": "web", "subject": "Orders API now uses cursors", "body": "OrdersTable still sends offset."})),
        ("summary".to_owned(), serde_json::json!({"done": "reviewed pagination", "open": "web still uses offset"})),
        // Refused when called (no such member alias form): answered during
        // the turn, so it publishes nothing and raises nothing.
        ("message".to_owned(), serde_json::json!({"to": "Web!", "subject": "x", "body": "y"})),
    ];
    let journal = |tools: bool| {
        let fixture = FixtureV1::new(if tools { "acts-tools" } else { "acts-blocks" });
        let mut service = CollaborationServiceV1::new(Some(fixture.paths())).unwrap();
        let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
        service.set_tools(&id, tools).unwrap();
        let turn = if tools {
            let mut activity = TaskActivityV1::new(0);
            for (tool, arguments) in &calls {
                activity.apply(NativeActivityV1::CollaborationCall { tool: tool.clone(), arguments: arguments.clone() }, None);
            }
            TurnEndedV1 { activity: Some(activity), ..ended("t1", ProviderV1::Codex, &fixture.api, Some("Found it.")) }
        } else {
            ended("t1", ProviderV1::Codex, &fixture.api, Some(&blocks))
        };
        service.turn_ended(&turn).unwrap();
        entries(&service, &id)
            .into_iter()
            .filter(|entry| !matches!(entry.body, EntryBodyV1::Turn { .. } | EntryBodyV1::User { .. }))
            // The same entries, with the same authority: basis and status
            // (a message waits for approval either way).
            .map(|entry| (entry.body, entry.basis, entry.status))
            .collect::<Vec<_>>()
    };
    let by_blocks = journal(false);
    let by_tools = journal(true);
    assert_eq!(by_tools, by_blocks);
    assert!(by_tools.iter().any(|(body, basis, status)| matches!(body, EntryBodyV1::Message { to, hop: 1, .. } if to == "web")
        && *basis == BasisV1::Claim && *status == Some(StatusV1::Waiting)));
    assert!(by_tools.iter().any(|(body, ..)| matches!(body, EntryBodyV1::Summary { .. })));
    assert!(!by_tools.iter().any(|(body, ..)| matches!(body, EntryBodyV1::Attention { .. })), "{by_tools:?}");
}

#[test]
fn a_member_gets_the_tools_and_its_view_only_where_its_collaboration_uses_them() {
    let fixture = FixtureV1::new("tools-switch");
    let mut service = CollaborationServiceV1::new(Some(fixture.paths())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    // Off by default: no tools, and the note says nothing of them.
    assert!(service.member_tools(&id, "web", &[]).is_none());
    service.user_message(&id, "web", "Start.").unwrap();
    let plans = service.plan_starts(free);
    assert!(!plans[0].prompt.contains("`maris` tools"), "{}", plans[0].prompt);
    service.started(&plans[0], "w1").unwrap();
    // api sends web a message; then the user turns the tools on.
    service.turn_ended(&ended("a1", ProviderV1::Codex, &fixture.api, Some(TO_WEB))).unwrap();
    service.turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some("Reading."))).unwrap();
    service.set_tools(&id, true).unwrap();
    assert!(entries(&service, &id).iter().any(|entry| matches!(&entry.body,
        EntryBodyV1::User { action: UserActionV1::ToolsChanged { enabled: true, pull: false } })));
    let (tools, view) = service.member_tools(&id, "web", &[]).expect("tools for a member on this device");
    assert!(tools.view.starts_with(fixture.paths().app_data_dir.join("collaboration-tools")));
    assert!(view.contains("your view as \"web\""), "{view}");
    // api's message to web waits for approval: not in web's view.
    assert!(!view.contains("OrdersTable"), "an unapproved message is not readable: {view}");
    // The note changed, so it comes in full, now with the tools; the blocks stay.
    service.user_message(&id, "web", "Go on.").unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("`maris` tools carry the same acts") && web.prompt.contains("```pastey-message to=<member>"), "{}", web.prompt);
    assert!(!web.note_digest.is_empty());
    // Off again: gone from the next turn on.
    service.set_tools(&id, false).unwrap();
    assert!(service.member_tools(&id, "web", &[]).is_none());
}

#[test]
fn a_member_another_scheduler_pass_is_starting_is_not_started_twice() {
    // X1: `drive` ran after a command while the scheduler's pass was still
    // between planning a member's turn and starting it; both started it,
    // the second start was refused, and the member was paused.
    let fixture = FixtureV1::new("claim");
    let (mut service, id) = service_with(&fixture);
    service.user_message(&id, "web", "Go.").unwrap();
    let first = service.claim_starts(service.plan_starts(free));
    assert_eq!(first.len(), 1);
    // A second pass meanwhile plans the same turn, and leaves it.
    assert!(service.claim_starts(service.plan_starts(free)).is_empty());
    service.started(&first[0], "w1").unwrap();
    assert!(!member(&service, &id, "web").paused);
    // Released once recorded: a refused start is released too.
    service.turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some("Done."))).unwrap();
    service.user_message(&id, "web", "Again.").unwrap();
    let again = service.claim_starts(service.plan_starts(free));
    assert_eq!(again.len(), 1);
    service.start_refused(&again[0], "the folder is busy").unwrap();
    service.resume_member(&id, "web").ok();
    assert_eq!(service.claim_starts(service.plan_starts(free)).len(), 1, "a refused start is no longer claimed");
}

#[test]
fn the_view_shows_a_message_only_once_delivered_and_pull_announces_it_without_its_text() {
    let fixture = FixtureV1::new("pull");
    let mut service = CollaborationServiceV1::new(Some(fixture.paths())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    assert!(service.set_binding(&id, false, true).is_err(), "pull needs the tools");
    service.set_binding(&id, true, true).unwrap();
    // api messages web; it waits for the user's approval.
    service.turn_ended(&ended("a1", ProviderV1::Codex, &fixture.api, Some(TO_WEB))).unwrap();
    let message = entries(&service, &id)
        .into_iter()
        .find(|entry| matches!(&entry.body, EntryBodyV1::Message { to, .. } if to == "web"))
        .unwrap();
    assert_eq!(message.status, Some(StatusV1::Waiting));
    let (_, view) = service.member_tools(&id, "web", &[]).unwrap();
    assert!(!view.contains("OrdersTable"), "{view}");
    // Approved, with a user message beside it: web's turn delivers both.
    service.approve(&id, &[message.id.clone()]).unwrap();
    service.user_message(&id, "web", "Check the table.").unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap().clone();
    assert!(web.entry_ids.contains(&message.id));
    // The prompt announces api's message (sender, subject, size), never its
    // text; the user's own message comes in full.
    assert!(web.prompt.contains("subject: Orders API now uses cursors") && web.prompt.contains("read it with the `read` tool"), "{}", web.prompt);
    assert!(!web.prompt.contains("OrdersTable still sends offset"), "{}", web.prompt);
    assert!(web.prompt.contains("Check the table."));
    assert!(web.prompt.contains("arrives as one line with its sender and subject"), "{}", web.prompt);
    // Its view, written for this turn, holds the text.
    let (_, view) = service.member_tools(&id, "web", &web.entry_ids).unwrap();
    assert!(view.contains("OrdersTable still sends offset"), "{view}");
    // Once delivered it stays readable.
    service.started(&web, "w1").unwrap();
    service.turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some("Noted."))).unwrap();
    let (_, view) = service.member_tools(&id, "web", &[]).unwrap();
    assert!(view.contains("OrdersTable still sends offset"), "{view}");
    // Without pull, the same message comes in full.
    service.set_binding(&id, true, false).unwrap();
    service.turn_ended(&ended("a2", ProviderV1::Codex, &fixture.api, Some(TO_WEB))).unwrap();
    let again = entries(&service, &id).into_iter().rev().find(|entry| matches!(&entry.body, EntryBodyV1::Message { to, .. } if to == "web")).unwrap();
    service.approve(&id, &[again.id]).unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("OrdersTable still sends offset"), "{}", web.prompt);
}

#[test]
fn a_turn_whose_outcome_is_unknown_and_still_holds_its_folder_is_shown_and_told_once() {
    // X2: Codex finished but Maris could not confirm it; the member's folder
    // stayed held and it showed "ending" with nothing in the Journal.
    let fixture = FixtureV1::new("unresolved");
    let (mut service, id) = service_with(&fixture);
    let held = |_: &Path| MemberRuntimeV1 { busy: true, live: None, unresolved: Some("native-agent:t9".into()) };
    let view = service.view(&id, held).unwrap();
    let api = view.summary.members.iter().find(|member| member.member.alias == "api").unwrap();
    assert!(matches!(api.condition, MemberConditionV1::OutcomeUnknown), "{:?}", api.condition);
    // Plainly busy (a turn ending normally) is still "ending".
    let ending = |_: &Path| MemberRuntimeV1 { busy: true, live: None, unresolved: None };
    let view = service.view(&id, ending).unwrap();
    assert!(matches!(view.summary.members[0].condition, MemberConditionV1::Ending));
    // Told once, as something only the user can act on.
    let folder = fixture.api.clone();
    service.note_unresolved_turns(&[(folder.clone(), "native-agent:t9".into())]).unwrap();
    service.note_unresolved_turns(&[(folder, "native-agent:t9".into())]).unwrap();
    let told: Vec<_> = entries(&service, &id)
        .into_iter()
        .filter(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.starts_with("Maris cannot tell how api's turn ended")))
        .collect();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].status, Some(StatusV1::Open));
    assert!(matches!(&told[0].body, EntryBodyV1::Attention { text } if text.contains("folder stays held") && text.contains("Stop api")));
    assert!(service.needs_you_items(idle).iter().any(|item| item.text.starts_with("Maris cannot tell")));
    // Nothing starts there meanwhile: the folder is busy.
    service.user_message(&id, "api", "Go on.").unwrap();
    assert!(service.plan_starts(|_| true).is_empty());
}

#[test]
fn acts_over_a_turns_limits_are_refused_the_same_way_whichever_binding_carried_them() {
    // A tool call is checked when made, but the per-turn limits are applied
    // at the turn's end, to calls and blocks together: a second summary is
    // refused and its author told, as for blocks.
    let fixture = FixtureV1::new("limits");
    let mut service = CollaborationServiceV1::new(Some(fixture.paths())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    service.set_tools(&id, true).unwrap();
    let mut activity = TaskActivityV1::new(0);
    for done in ["first stage", "second stage"] {
        activity.apply(NativeActivityV1::CollaborationCall { tool: "summary".into(), arguments: serde_json::json!({"done": done}) }, None);
    }
    service
        .turn_ended(&TurnEndedV1 { activity: Some(activity), ..ended("t1", ProviderV1::Codex, &fixture.api, Some("Done.")) })
        .unwrap();
    let all = entries(&service, &id);
    assert_eq!(all.iter().filter(|entry| matches!(entry.body, EntryBodyV1::Summary { .. })).count(), 1);
    assert!(all.iter().any(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("only one summary"))));
    assert!(all.iter().any(|entry| matches!(&entry.body, EntryBodyV1::Message { from, to, subject, .. }
        if from == PASTEY_ALIAS && to == "api" && subject.starts_with("Not taken"))), "its author is told");
}

#[test]
fn a_plan_acceptance_that_names_content_commits_only_to_that_content() {
    let fixture = FixtureV1::new("accept-digest");
    let (mut service, id) = plan_first(&fixture);
    service.user_message(&id, "api", "Plan.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "p1").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(PROPOSAL))).unwrap();
    // web is shown r1 with its digest, in the notice and in its plan section.
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap().clone();
    let digest = web.prompt.split("accept=r1@").nth(1).map(|rest| rest[..plan::DIGEST_CHARS].to_owned()).expect("a digest is shown");
    assert!(web.prompt.contains(&format!("```pastey-plan accept=r1@{digest}```")), "{}", web.prompt);
    // A digest that is not r1's content: not taken, and only web is told.
    service.started(&web, "p2").unwrap();
    service.turn_ended(&ended("p2", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r1@000000000000\n```\n"))).unwrap();
    assert_eq!(service.item(&id).unwrap().record.phase, PhaseV1::Planning);
    let refused = entries(&service, &id).into_iter().find(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("not the revision you read"))).unwrap();
    assert_eq!(refused.status, None, "told to its author, not the user");
    // The right digest: taken, with the content it accepted recorded.
    service.user_message(&id, "web", "Accept it.").unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap().clone();
    service.started(&web, "p3").unwrap();
    service.turn_ended(&ended("p3", ProviderV1::ClaudeCode, &fixture.web, Some(&format!("```pastey-plan accept=r1@{digest}\n```\n")))).unwrap();
    assert!(entries(&service, &id).iter().any(|entry| matches!(&entry.body,
        EntryBodyV1::PlanAccepted { revision: 1, digest: Some(recorded) } if *recorded == digest)));
}

#[test]
fn a_file_deliverable_is_recorded_by_its_sha256_and_shown_to_the_owners_that_depend_on_it() {
    use sha2::Digest;
    let fixture = FixtureV1::new("file-artifact");
    let (mut service, id) = plan_first(&fixture);
    service.user_message(&id, "api", "Plan.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "p1").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(PROPOSAL))).unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    service.started(web, "p2").unwrap();
    service.turn_ended(&ended("p2", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r1\n```\n"))).unwrap();
    assert_eq!(service.item(&id).unwrap().record.phase, PhaseV1::Implementing);
    // api delivers a file in its own folder.
    std::fs::create_dir_all(fixture.api.join("out")).unwrap();
    std::fs::write(fixture.api.join("out/lib.txt"), b"split crate v1\n").unwrap();
    let expected = format!("{:x}", sha2::Sha256::digest(b"split crate v1\n"));
    let plans = service.plan_starts(free);
    let api = plans.iter().find(|plan| plan.alias == "api").unwrap();
    assert!(api.prompt.contains("artifact=file:<path>"), "{}", api.prompt);
    service.started(api, "i1").unwrap();
    service.turn_ended(&ended("i1", ProviderV1::Codex, &fixture.api, Some("Done.\n\n```pastey-plan\ndone: split artifact=file:out/lib.txt\n```\n"))).unwrap();
    let all = entries(&service, &id);
    assert!(all.iter().any(|entry| matches!(&entry.body, EntryBodyV1::PlanProgress { verified, .. }
        if verified.iter().any(|line| line.contains(&expected) && line.contains("out/lib.txt")))), "{all:?}");
    assert!(!all.iter().any(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("unverified"))));
    // web, whose task depends on it, is told the digest to compare with.
    let ready = all.iter().find_map(|entry| match &entry.body {
        EntryBodyV1::Message { to, subject, body, .. } if to == "web" && subject == "Ready: task ui" => Some(body.clone()),
        _ => None,
    }).unwrap();
    assert!(ready.contains(&expected), "{ready}");
    // Paths that leave the folder are never read.
    let outside = fixture.api.parent().unwrap().join("outside.txt");
    std::fs::write(&outside, b"secret").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, fixture.api.join("out/link.txt")).unwrap();
    for path in ["../outside.txt", "/etc/hosts", "out/link.txt"] {
        let (found, line) = super::verify_file(&fixture.api, path, "split");
        assert!(!found, "{path}: {line}");
        assert!(!line.contains("SHA-256"), "{line}");
    }
}

fn evidence_turn(task: &str, provider: ProviderV1, folder: &Path, reply: &str, runs: &[(&str, &str, &str)]) -> TurnEndedV1 {
    let mut activity = TaskActivityV1::new(0);
    for (invocation, command, output) in runs {
        activity.apply(
            NativeActivityV1::CommandOutput { invocation: (*invocation).into(), command: (*command).into(), exit: Some(0), failed: false, output: (*output).into() },
            None,
        );
    }
    TurnEndedV1 { activity: Some(activity), ..ended(task, provider, folder, Some(reply)) }
}

const ATTEST_REPLY: &str = "Checked.\n\n```pastey-message to=web\nsubject: Checksum\n\ndata.bin is 9d844d12ab.\n```\n\n```pastey-attest\nvalue: 9d844d12ab\ncommand: shasum -a 256 data.bin\n```\n";

#[test]
fn an_attestation_names_the_run_it_checked_and_only_the_last_run_of_a_command_counts() {
    let fixture = FixtureV1::new("attest-runs");
    let (mut service, id) = service_with(&fixture);
    service.set_attestation(&id, true).unwrap();
    assert!(service.member_attests(&id, "api"));
    // Two runs of the same command, told apart by their invocation ids. The
    // value is only in the first: not attested, and the record says why.
    let wrapped = "/bin/zsh -lc 'shasum -a 256 data.bin'";
    service
        .turn_ended(&evidence_turn("t1", ProviderV1::Codex, &fixture.api, ATTEST_REPLY, &[("c1", wrapped, "9d844d12ab  data.bin\n"), ("c2", wrapped, "0000ffff  data.bin\n")]))
        .unwrap();
    let attested = |service: &CollaborationServiceV1| -> Vec<EntryBodyV1> {
        entries(service, &id).into_iter().filter(|entry| matches!(entry.body, EntryBodyV1::Attested { .. })).map(|entry| entry.body).collect()
    };
    let first = attested(&service);
    let [EntryBodyV1::Attested { matched: false, invocation: Some(run), reason: Some(reason), task_id, .. }] = &first[..] else { panic!("{first:?}") };
    assert_eq!((run.run, run.runs, run.ordinal), (2, 2, 2));
    assert!(reason.contains("not in the last run") && reason.contains("it was in run 1"), "{reason}");
    assert_eq!(task_id, "t1");
    assert!(entries(&service, &id).iter().any(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("Nothing was attested"))));
    // The last run holds it: attested, naming that invocation (not the other).
    service
        .turn_ended(&evidence_turn("t2", ProviderV1::Codex, &fixture.api, ATTEST_REPLY, &[("c3", wrapped, "0000ffff  data.bin\n"), ("c4", wrapped, "9d844d12ab  data.bin\n")]))
        .unwrap();
    let all = attested(&service);
    let EntryBodyV1::Attested { matched: true, invocation: Some(run), reason: None, task_id, .. } = &all[1] else { panic!("{all:?}") };
    assert_eq!((run.run, run.runs, run.exit), (2, 2, Some(0)));
    assert_eq!(run.reference, blake3::hash(b"c4").to_hex()[..12].to_owned());
    assert_eq!(task_id, "t2");
    // A different command, or none observed: not attested.
    service.turn_ended(&evidence_turn("t3", ProviderV1::Codex, &fixture.api, ATTEST_REPLY, &[("c5", "echo 9d844d12ab", "9d844d12ab\n")])).unwrap();
    service.turn_ended(&ended("t4", ProviderV1::Codex, &fixture.api, Some(ATTEST_REPLY))).unwrap();
    let all = attested(&service);
    assert!(matches!(&all[2], EntryBodyV1::Attested { matched: false, reason: Some(reason), .. } if reason.contains("exactly the quoted command")));
    assert!(matches!(&all[3], EntryBodyV1::Attested { matched: false, reason: Some(reason), .. } if reason.contains("no command output")));
    // Off: nothing is observed, and a request says so.
    service.set_attestation(&id, false).unwrap();
    assert!(!service.member_attests(&id, "api"));
    service.turn_ended(&evidence_turn("t5", ProviderV1::Codex, &fixture.api, ATTEST_REPLY, &[("c6", wrapped, "9d844d12ab\n")])).unwrap();
    assert!(matches!(attested(&service).last(), Some(EntryBodyV1::Attested { matched: false, reason: Some(reason), .. }) if reason.contains("attestation is off")));
    // Never replicated: what this device observed stays here.
    assert!(super::device_private(&all[1]));
}

#[test]
fn an_attestation_reaches_another_member_only_with_its_delivered_message_and_never_claims_correctness() {
    let fixture = FixtureV1::new("attest-approval");
    let mut service = CollaborationServiceV1::new(Some(fixture.paths())).unwrap();
    let id = service.create_released("orders-v2", "Cursor pagination", fixture.members()).unwrap();
    service.set_tools(&id, true).unwrap();
    service.set_attestation(&id, true).unwrap();
    service
        .turn_ended(&evidence_turn("t1", ProviderV1::Codex, &fixture.api, ATTEST_REPLY, &[("c1", "shasum -a 256 data.bin", "9d844d12ab  data.bin\n")]))
        .unwrap();
    let message = entries(&service, &id).into_iter().find(|entry| matches!(&entry.body, EntryBodyV1::Message { to, .. } if to == "web")).unwrap();
    assert_eq!(message.status, Some(StatusV1::Waiting), "an attestation changes nothing about approval");
    // Before approval: nothing of it reaches web, in a prompt or its view.
    assert!(service.plan_starts(free).iter().all(|plan| plan.alias != "web"));
    let (_, view) = service.member_tools(&id, "web", &[]).unwrap();
    assert!(!view.contains("9d844d12ab"), "{view}");
    // Approved: delivered with Maris's line, worded as output membership.
    service.approve(&id, &[message.id.clone()]).unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("Maris: `9d844d12ab` appeared in the output api's harness reported for `shasum -a 256 data.bin` (run 1 of 1"), "{}", web.prompt);
    assert!(web.prompt.contains("not a check that the value is right"));
    let (_, view) = service.member_tools(&id, "web", &web.entry_ids).unwrap();
    assert!(view.contains("appeared in the output api's harness reported"), "{view}");
    // A message of another turn quoting the value carries no such line.
    service.turn_ended(&ended("t2", ProviderV1::Codex, &fixture.api, Some("```pastey-message to=web\nsubject: Again\n\nStill 9d844d12ab.\n```\n"))).unwrap();
    let again = entries(&service, &id).into_iter().rev().find(|entry| matches!(&entry.body, EntryBodyV1::Message { to, subject, .. } if to == "web" && subject == "Again")).unwrap();
    let item = service.item(&id).unwrap();
    assert_eq!(super::attestation_lines(item, &again, "Still 9d844d12ab."), "");
}

#[test]
fn an_attestation_by_tool_is_the_same_fact_as_by_block() {
    let journal = |tools: bool| {
        let fixture = FixtureV1::new(if tools { "attest-tool" } else { "attest-block" });
        let (mut service, id) = service_with(&fixture);
        service.set_attestation(&id, true).unwrap();
        let mut turn = evidence_turn("t1", ProviderV1::ClaudeCode, &fixture.web, if tools { "Done." } else { "Done.\n\n```pastey-attest\nvalue: T=801\ncommand: python3 verify.py --tier full\n```\n" }, &[("b1", "python3 verify.py --tier full", "PASS\n  Toffolis=801  qubits=69\nT=801, Q=69\n")]);
        if tools {
            turn.activity.as_mut().unwrap().apply(NativeActivityV1::CollaborationCall { tool: "attest".into(), arguments: serde_json::json!({"value": "T=801", "command": "python3 verify.py --tier full"}) }, None);
        }
        service.turn_ended(&turn).unwrap();
        entries(&service, &id).into_iter().filter(|entry| matches!(entry.body, EntryBodyV1::Attested { .. })).map(|entry| (entry.body, entry.basis)).collect::<Vec<_>>()
    };
    let by_block = journal(false);
    assert_eq!(journal(true), by_block);
    assert!(matches!(&by_block[..], [(EntryBodyV1::Attested { matched: true, .. }, BasisV1::Fact)]), "{by_block:?}");
}

#[test]
fn an_independent_rederivation_is_kept_from_the_original_and_its_agreement_recorded() {
    use sha2::Digest;
    const INDEPENDENT: &str = "```pastey-plan\nunderstanding: build the table, and check it independently\ntask build: Build the table | owner=api | deliver=out/table.txt\ntask check: Build the table again | owner=web | independent=build | deliver=out/table.txt\nintegration: compare the digests\n```\n";
    let fixture = FixtureV1::new("independence");
    let (mut service, id) = plan_first(&fixture);
    service.user_message(&id, "api", "Plan.").unwrap();
    let plans = service.plan_starts(free);
    assert!(plans[0].prompt.contains("independent=<a task it re-derives"), "{}", plans[0].prompt);
    service.started(&plans[0], "p1").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(INDEPENDENT))).unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    service.started(web, "p2").unwrap();
    service.turn_ended(&ended("p2", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r1\n```\n"))).unwrap();
    assert_eq!(service.item(&id).unwrap().record.phase, PhaseV1::Implementing);
    // web is told its commitment.
    service.user_message(&id, "web", "Start.").unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    assert!(web.prompt.contains("check re-derives build independently: do not use build's deliverable"), "{}", web.prompt);
    // api delivers first; its digest is withheld from web while check is open.
    let table = b"1 2 3\n";
    let expected = format!("{:x}", sha2::Sha256::digest(table));
    for folder in [&fixture.api, &fixture.web] {
        std::fs::create_dir_all(folder.join("out")).unwrap();
        std::fs::write(folder.join("out/table.txt"), table).unwrap();
    }
    service.turn_ended(&ended("i1", ProviderV1::Codex, &fixture.api, Some("```pastey-plan\ndone: build artifact=file:out/table.txt\n```\n"))).unwrap();
    let view_of = |service: &CollaborationServiceV1, alias: &str| {
        let item = service.item(&id).unwrap();
        super::member_view(item, item.member(alias).unwrap(), &[])
    };
    let web_view = view_of(&service, "web");
    assert!(!web_view.contains(&expected), "withheld from the independent owner: {web_view}");
    let api_view = view_of(&service, "api");
    assert!(api_view.contains(&expected), "{api_view}");
    // web re-derives it and reports done: agreement and contact recorded.
    service.turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan\ndone: check artifact=file:out/table.txt\n```\n"))).unwrap();
    let lines: Vec<String> = entries(&service, &id)
        .into_iter()
        .filter_map(|entry| match entry.body { EntryBodyV1::PlanProgress { verified, .. } => Some(verified), _ => None })
        .flatten()
        .collect();
    let independence = lines.iter().find(|line| line.starts_with("task check: independent of build")).expect("recorded");
    assert!(independence.contains("same SHA-256 as build's deliverable") && independence.contains("web received 0 messages from api"), "{independence}");
    // Once done, the original's digest is no longer withheld.
    let web_view = view_of(&service, "web");
    assert!(web_view.contains(&expected), "{web_view}");
    // Measured: two verified deliverables, one digest both delivered, and
    // the independent agreement with no contact.
    let metrics = service.metrics(&id).unwrap();
    assert_eq!((metrics.deliverables.verified, metrics.deliverables.shared_digests), (2, 1));
    assert_eq!(
        metrics.deliverables.independence,
        vec![super::metrics::IndependenceMetricV1 { task: "check".into(), of: "build".into(), agreed: Some(true), contact: 0 }]
    );
}

#[test]
fn a_collaborations_communication_and_execution_are_measured_from_its_journal_alone() {
    let fixture = FixtureV1::new("metrics");
    let (mut service, id) = service_with(&fixture);
    // api's turn: Maris saw it start; its reply publishes a message and a
    // summary with blocks; its harness reported activity.
    service.turn_starting(&id, "api", manifest::scan(&fixture.api)).unwrap();
    let mut activity = TaskActivityV1::new(0);
    activity.apply(NativeActivityV1::Started { id: "c".into(), label: "cargo test".into(), command: true }, None);
    activity.apply(NativeActivityV1::Finished { id: "c".into(), failed: true }, None);
    activity.apply(NativeActivityV1::Denied { label: "git push".into() }, None);
    service.turn_ended(&TurnEndedV1 { activity: Some(activity), ..ended("a1", ProviderV1::Codex, &fixture.api, Some(TO_WEB)) }).unwrap();
    // The user approves it; web's turn delivers it.
    let message = entries(&service, &id).into_iter().find(|entry| matches!(&entry.body, EntryBodyV1::Message { to, .. } if to == "web")).unwrap();
    service.approve(&id, &[message.id]).unwrap();
    let plans = service.plan_starts(free);
    service.turn_starting(&id, "web", manifest::scan(&fixture.web)).unwrap();
    service.started(&plans[0], "w1").unwrap();
    // web answers through the tools.
    let mut activity = TaskActivityV1::new(0);
    activity.apply(NativeActivityV1::CollaborationCall { tool: "summary".into(), arguments: serde_json::json!({"done": "table on cursors"}) }, None);
    activity.apply(NativeActivityV1::CollaborationCall { tool: "message".into(), arguments: serde_json::json!({"to": "Web!", "subject": "x", "body": "y"}) }, None);
    service.turn_ended(&TurnEndedV1 { activity: Some(activity), ..ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some("Done.")) }).unwrap();
    let metrics = service.metrics(&id).unwrap();
    let api = metrics.members.iter().find(|member| member.alias == "api").unwrap();
    assert_eq!((api.turns, api.completed_turns, api.commands, api.failed_commands, api.denied), (1, 1, 1, 1, 1));
    assert_eq!((api.files_changed, api.files_observed), (0, 0));
    assert_eq!((api.acts_by_blocks, api.acts_by_tools, api.messages_sent, api.summaries), (2, 0, 1, 1));
    let web = metrics.members.iter().find(|member| member.alias == "web").unwrap();
    assert_eq!((web.acts_by_blocks, web.acts_by_tools, web.summaries), (0, 1, 1), "a refused call is no act");
    assert_eq!((metrics.messages.between_members, metrics.messages.delivered), (1, 1));
    assert_eq!(metrics.messages.delivery_seconds.count, 1, "measured from the delivering turn's observed start");
    assert_eq!(metrics.messages.deepest_hop, 1);
    assert_eq!(metrics.acts.summaries, 2);
    // Counts and times only: no message text, command or value.
    let shown = serde_json::to_string(&metrics).unwrap();
    for content in ["OrdersTable", "cargo test", "git push", "table on cursors"] {
        assert!(!shown.contains(content), "{content} in {shown}");
    }
}

/// LV (2026-11-30): a command wrote a file the harness reported no edit
/// for, so `filesChanged` read 0 while Maris's own scan saw it; and a
/// refused attestation was counted twice, as a refused act and as an
/// attestation not matched.
#[test]
fn metrics_count_files_maris_saw_change_and_each_refused_attestation_once() {
    let fixture = FixtureV1::new("metrics-lv");
    let (mut service, id) = service_with(&fixture);
    service.set_attestation(&id, true).unwrap();
    service.turn_starting(&id, "api", manifest::scan(&fixture.api)).unwrap();
    // The command creates a file; the harness reports it only as a command.
    std::fs::write(fixture.api.join(".tick"), "1").unwrap();
    let reply = "Ran it.\n\n```pastey-attest\nvalue: tick=7\ncommand: python3 tick.py\n```\n";
    service
        .turn_ended_observed(&evidence_turn("a1", ProviderV1::Codex, &fixture.api, reply, &[("b1", "python3 tick.py", "tick=1\n")]), Some(manifest::scan(&fixture.api)))
        .unwrap();
    let metrics = service.metrics(&id).unwrap();
    let api = metrics.members.iter().find(|member| member.alias == "api").unwrap();
    assert_eq!((api.files_changed, api.files_observed), (0, 1), "edits the harness reported, and what Maris's scans saw");
    assert_eq!((metrics.acts.attestations_not_matched, metrics.acts.refused), (1, 0), "a refused attestation is counted once");
}

#[test]
fn a_codex_command_left_running_after_its_turn_is_shown_to_the_user() {
    // X4/V1: a command Codex ran in the background (unified exec) outlived a
    // stopped turn; Maris had shown the folder as free. Now it says so.
    let fixture = FixtureV1::new("unfinished");
    let (mut service, id) = service_with(&fixture);
    let turn_with = |task: &str, provider: ProviderV1, folder: &Path, finish: bool| {
        let mut activity = TaskActivityV1::new(0);
        activity.apply(NativeActivityV1::Started { id: "c1".into(), label: "/bin/zsh -lc 'python3 slow.py'".into(), command: true }, None);
        activity.apply(NativeActivityV1::Started { id: "m1".into(), label: "maris · read".into(), command: false }, None);
        if finish {
            activity.apply(NativeActivityV1::Finished { id: "c1".into(), failed: false }, None);
        }
        TurnEndedV1 { activity: Some(activity), ..ended(task, provider, folder, Some("Started it.")) }
    };
    let unfinished = |service: &CollaborationServiceV1| {
        entries(service, &id)
            .into_iter()
            .filter(|entry| matches!(&entry.body, EntryBodyV1::Attention { text } if text.contains("never reported finished")))
            .collect::<Vec<_>>()
    };
    service.turn_ended(&turn_with("t1", ProviderV1::Codex, &fixture.api, true)).unwrap();
    assert!(unfinished(&service).is_empty(), "a finished command is not reported");
    service.turn_ended(&turn_with("t2", ProviderV1::Codex, &fixture.api, false)).unwrap();
    let shown = unfinished(&service);
    assert_eq!(shown.len(), 1, "one command, not the unfinished tool call");
    let EntryBodyV1::Attention { text } = &shown[0].body else { unreachable!() };
    assert!(text.contains("1 command its harness never reported finished: `/bin/zsh -lc 'python3 slow.py'`"), "{text}");
    assert!(text.contains("may still be running in api's folder: Maris does not stop processes"), "{text}");
    assert!(shown[0].needs_user());
    // Claude Code: not observed there, so not claimed.
    service.turn_ended(&turn_with("t3", ProviderV1::ClaudeCode, &fixture.web, false)).unwrap();
    assert_eq!(unfinished(&service).len(), 1);
}

#[test]
fn a_rederivation_finished_before_its_original_has_its_agreement_recorded_when_the_original_is_done() {
    // X4: run in parallel, the independent task was often reported done
    // first, and its record said "no two file digests to compare" for good.
    const INDEPENDENT: &str = "```pastey-plan\nunderstanding: build the table, and check it independently\ntask build: Build the table | owner=api | deliver=out/table.txt\ntask check: Build the table again | owner=web | independent=build | deliver=out/table.txt\nintegration: compare the digests\n```\n";
    let fixture = FixtureV1::new("independence-first");
    let (mut service, id) = plan_first(&fixture);
    service.user_message(&id, "api", "Plan.").unwrap();
    let plans = service.plan_starts(free);
    service.started(&plans[0], "p1").unwrap();
    service.turn_ended(&ended("p1", ProviderV1::Codex, &fixture.api, Some(INDEPENDENT))).unwrap();
    let plans = service.plan_starts(free);
    let web = plans.iter().find(|plan| plan.alias == "web").unwrap();
    service.started(web, "p2").unwrap();
    service.turn_ended(&ended("p2", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan accept=r1\n```\n"))).unwrap();
    for (folder, bytes) in [(&fixture.api, b"1 2 3\n"), (&fixture.web, b"1 2 4\n")] {
        std::fs::create_dir_all(folder.join("out")).unwrap();
        std::fs::write(folder.join("out/table.txt"), bytes).unwrap();
    }
    // web finishes first: nothing to compare yet.
    service.turn_ended(&ended("w1", ProviderV1::ClaudeCode, &fixture.web, Some("```pastey-plan\ndone: check artifact=file:out/table.txt\n```\n"))).unwrap();
    // api finishes after, and messages web: not contact, check was closed.
    let done = "Done.\n\n```pastey-message to=web\nsubject: build\n\nbuild is done.\n```\n\n```pastey-plan\ndone: build artifact=file:out/table.txt\n```\n";
    service.turn_ended(&ended("i1", ProviderV1::Codex, &fixture.api, Some(done))).unwrap();
    let lines: Vec<String> = entries(&service, &id)
        .into_iter()
        .filter_map(|entry| match entry.body { EntryBodyV1::PlanProgress { verified, .. } => Some(verified), _ => None })
        .flatten()
        .filter(|line| line.starts_with("task check: independent of build"))
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("no two file digests"), "{}", lines[0]);
    assert!(lines[1].contains("its file's SHA-256 differs from build's deliverable") && lines[1].contains("web received 0 messages from api"), "{}", lines[1]);
    // The metrics keep the later record only.
    let metrics = service.metrics(&id).unwrap();
    assert_eq!(
        metrics.deliverables.independence,
        vec![super::metrics::IndependenceMetricV1 { task: "check".into(), of: "build".into(), agreed: Some(false), contact: 0 }]
    );
}
