//! Read-only DSH projections. A different ACP process's live state is
//! unknown until DSH itself acquires or refuses the writer lease.
use super::*;
use crate::native_agent::{
    agent_config::{config_field, config_value, AgentConfigScopeV1},
    capability::dsh::runtime,
    capability::NativeSessionRefV1,
};
use serde_json::{json, Value};

const SOURCE: &str = "DSH sessionQuery";

pub(crate) fn native_default() -> NativeAgentConfigV1 {
    let mut config = NativeAgentConfigV1::unknown(
        PROVIDER_DSH,
        AgentConfigScopeV1::NativeDefault,
        "DSH ACP profile",
        "DSH default unavailable.",
    );
    if let Some((provider, model)) = runtime::default_route() {
        config.model_provider = Some(provider);
        config.model = Some(model);
        config.note = None;
    }
    config
}

fn session(row: &Value, folders: &[PathBuf]) -> Option<NativeSessionV1> {
    let folder = in_workspaces(row["cwd"].as_str()?, folders)?;
    let session_id = NativeSessionRefV1::named(PROVIDER_DSH, row["id"].as_str()?)?.session_id;
    let live = LiveObservationV1 {
        state: LiveStateV1::Unknown,
        source: SOURCE.into(),
        observed_at_ms: now_ms(),
        detail: Some("DSH checks the writer lease on resume.".into()),
    };
    let quota = super::super::quota::error(&row["quota"]);
    let last_turn = LastTurnObservationV1 {
        reset_at_ms: quota.and_then(|q| q.0),
        outcome: match row["outcome"].as_str()? {
            _ if quota.is_some() => LastTurnV1::QuotaExhausted,
            "completed" => LastTurnV1::Completed,
            "aborted" | "interrupted" => LastTurnV1::Interrupted,
            "error" | "blocked" | "max-tokens" => LastTurnV1::Failed,
            "none" => LastTurnV1::None,
            "in_progress" => LastTurnV1::InProgress,
            _ => LastTurnV1::Unreadable,
        },
        at_ms: row["at"].as_u64(),
        source: SOURCE.into(),
        marker: config_value(row["marker"].as_str()?),
    };
    let (status, status_basis, resume) = derive_status(&live, &last_turn, folder.is_dir());
    let mut config = NativeAgentConfigV1::unknown(
        PROVIDER_DSH,
        AgentConfigScopeV1::Session,
        SOURCE,
        "No recorded model.",
    );
    let c = &row["config"];
    config.model_provider = config_field(c.get("provider"));
    config.model = config_field(c.get("model"));
    config.reasoning_effort = config_field(c.get("reasoningEffort"));
    if config.model.is_some() {
        config.note = None
    }
    Some(NativeSessionV1 {
        provider: PROVIDER_DSH,
        session_id,
        workspace: folder.to_string_lossy().into_owned(),
        title: row["title"].as_str().map(|s| quote(s, MAX_TITLE_CHARS)),
        origin: "unknown",
        origin_raw: row["origin"].as_str().map(|s| quote(s, 64)),
        created_at_ms: row["createdAt"].as_u64(),
        last_activity_at_ms: last_turn.at_ms,
        git_branch: None,
        live,
        last_turn,
        status,
        status_basis,
        resume,
        agent_config: Some(config),
    })
}

pub(super) fn discover(folders: &[PathBuf]) -> (Vec<NativeSessionV1>, ProviderObservationV1) {
    let result = runtime::query(json!({"folders":folders}));
    let mut found = Vec::new();
    let note = match result {
        Ok(value) => {
            found.extend(
                value["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|row| session(row, folders)),
            );
            (value["skipped"] == true)
                .then(|| "Some DSH sessions were unreadable or outside the list limit.".into())
        }
        Err(e) => {
            return (
                found,
                ProviderObservationV1 {
                    provider: PROVIDER_DSH,
                    history_readable: false,
                    live_source: None,
                    note: Some(e.message()),
                    native_default: None,
                },
            )
        }
    };
    (
        found,
        ProviderObservationV1 {
            provider: PROVIDER_DSH,
            history_readable: true,
            live_source: None,
            note,
            native_default: (folders.len() == 1).then(native_default),
        },
    )
}

fn read(folders: &[PathBuf], id: &str) -> AppResult<(NativeSessionV1, Value)> {
    let value = runtime::query(json!({"folders":folders,"id":id}))?;
    let row = &value["rows"][0];
    let s = session(row, folders)
        .filter(|s| s.session_id == id)
        .ok_or_else(|| AppError::InvalidInput("No readable DSH session in that folder.".into()))?;
    Ok((s, row.clone()))
}

fn entries(row: &Value) -> impl Iterator<Item = &Value> {
    row["entries"].as_array().into_iter().flatten()
}

pub(super) fn source_history(folders: &[PathBuf], id: &str) -> AppResult<Option<SourceHistoryV1>> {
    let (s, row) = read(folders, id)?;
    let mut history = SourceHistoryV1 {
        workspace: s.workspace.into(),
        changes_unavailable: true,
        ..Default::default()
    };
    for e in entries(&row) {
        let at = e["time"].as_u64();
        let text = e["text"].as_str().unwrap_or_default();
        if e["user"] == true {
            history.begin(at, text)
        } else {
            if !text.is_empty() {
                history.reply(at, text)
            }
            for tool in e["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                history.tool(at, tool)
            }
        }
    }
    Ok(Some(history.finish(row["complete"] == true)))
}

pub(super) fn inspect(folders: &[PathBuf], id: &str) -> AppResult<Option<NativeSessionSnapshotV1>> {
    let (session, row) = read(folders, id)?;
    let mut activity = ActivitySummaryV1::default();
    let mut recent = Vec::new();
    let mut complete = row["complete"] == true;
    for e in entries(&row) {
        let user = e["user"] == true;
        if user {
            activity.user_turns += 1
        } else {
            activity.agent_replies += 1
        }
        activity.tool_calls += e["tools"].as_array().map_or(0, Vec::len);
        if let Some(text) = e["text"].as_str().filter(|s| !s.is_empty()) {
            complete &= text.chars().count() <= MAX_QUOTE_CHARS;
            recent.push(SnapshotEntryV1 {
                role: if user { "user" } else { "agent_claim" },
                at_ms: e["time"].as_u64(),
                text: quote(text, MAX_QUOTE_CHARS),
            });
        }
    }
    complete &= recent.len() <= MAX_RECENT;
    recent.drain(..recent.len().saturating_sub(MAX_RECENT));
    let workspace = workspace_evidence(Path::new(&session.workspace), session.last_activity_at_ms);
    let evidence = vec![EvidenceV1::new(
        EvidenceBasisV1::Unknown,
        "Cross-process activity and changed-file attribution are unavailable. DSH checks the session lock on resume.",
        SOURCE,
    )];
    Ok(Some(NativeSessionSnapshotV1 {
        session,
        workspace,
        activity,
        recent,
        history_complete: complete,
        evidence,
    }))
}
