//! What a running native turn is doing, as its own harness reports it: the
//! progress half of Agent collaboration M2
//! (`docs/research/agent-collaboration-links.md`, "Progress during a turn").
//!
//! Adapters already receive these events (Codex `item/*` and
//! `turn/plan/updated`; Claude Code stream-json `tool_use` and
//! `tool_result`). They pass them on through
//! `NativeInvocationProgressV1::activity`; Core folds them into one bounded
//! record per task. No model is asked anything. Everything here is a runtime
//! report (the harness said so; Pastey did not verify it), except the plan,
//! which is the Agent's own statement.
//!
//! The record is Host-private: it is never part of a task status a peer can
//! read, because labels can hold command text and paths.

use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Plan steps kept for one task.
const MAX_PLAN_STEPS: usize = 20;
/// Characters kept of one plan step or action label.
const MAX_LABEL_CHARS: usize = 160;
/// Recent actions shown on the live card.
const RECENT_ACTIONS: usize = 3;
/// Changed paths kept for one task; more are only counted.
pub(crate) const MAX_TRACKED_FILES: usize = 50;
/// Action ids remembered to pair a start with its end.
const MAX_TRACKED_ACTIONS: usize = 512;
/// Labels kept of actions the harness refused for want of an approval;
/// more are only counted.
pub(crate) const MAX_DENIED_LABELS: usize = 3;
/// Calls to Maris's collaboration tools kept for one turn; their acts are
/// bounded per turn anyway (3 messages, a summary, a wait, a plan), so
/// more only repeat or retry.
pub(crate) const MAX_COLLABORATION_CALLS: usize = 16;
/// The largest arguments of one kept call (a plan's 6 KiB, quoted).
const MAX_CALL_BYTES: usize = 16 * 1024;
/// Command invocations whose output evidence one turn keeps (attestation).
pub(crate) const MAX_EVIDENCE_INVOCATIONS: usize = 64;
/// Bytes of one invocation's output that are hashed.
const MAX_EVIDENCE_OUTPUT_BYTES: usize = 64 * 1024;
/// Hashes kept of one invocation's output.
const MAX_EVIDENCE_HASHES: usize = 4096;
/// The exact command kept with its evidence.
const MAX_EVIDENCE_COMMAND_BYTES: usize = 4 * 1024;

/// One fact an adapter reports while its invocation runs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum NativeActivityV1 {
    /// The Agent's own plan, replacing any earlier one.
    Plan(Vec<NativePlanStepV1>),
    /// An action began: a shell command, a tool call or an edit. `id` pairs
    /// it with its `Finished`.
    Started {
        id: String,
        label: String,
        command: bool,
    },
    /// That action ended; `failed` when the harness reported it failed (a
    /// command's non-zero exit, a tool error, a declined request).
    Finished { id: String, failed: bool },
    /// Files the turn changed, as the harness named them.
    FilesChanged(Vec<PathBuf>),
    /// The harness compacted the session's context during the turn (Codex
    /// `contextCompaction`, Claude Code `compact_boundary`): what earlier
    /// turns told the Agent may now survive only as its own summary.
    Compacted,
    /// The harness refused an action because it needed an approval that was
    /// not given: Claude Code `-p` denies whatever would prompt and reports
    /// it in its result's `permission_denials`; Codex reports the item
    /// `declined` (by its auto-review or by the user). Not a failure of the
    /// Agent's work, and not something Maris answers or widens.
    Denied { label: String },
    /// A call to one of Maris's collaboration tools (the MCP binding) that
    /// its harness reported as completed, with the arguments it carried.
    /// Its act is taken when the turn ends, never before.
    CollaborationCall { tool: String, arguments: serde_json::Value },
    /// A command invocation of this exact turn ended, with the output its
    /// harness reported (only where Core asked for command evidence: a
    /// collaboration with attestation on). The output is reduced at once
    /// to hashes and never kept.
    CommandOutput {
        /// The harness's own id of this invocation (Codex item id, Claude
        /// Code tool_use id): what tells apart two runs of one command.
        invocation: String,
        command: String,
        exit: Option<i64>,
        failed: bool,
        output: String,
    },
}

/// What a turn keeps of one command invocation's output for attestation:
/// which invocation, its exact command, how it ended, and BLAKE3 hashes of
/// its output's normalised whole tokens and lines. No output text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CommandEvidenceV1 {
    /// Its place among this turn's reported invocations, from 1.
    pub(crate) ordinal: u32,
    /// An opaque reference to the native invocation id (BLAKE3, 12 hex).
    pub(crate) reference: String,
    pub(crate) command: String,
    pub(crate) exit: Option<i64>,
    pub(crate) failed: bool,
    /// The output reached the bound: what was past it is not evidence.
    pub(crate) truncated: bool,
    native_id: String,
    hashes: std::collections::HashSet<[u8; 32]>,
}

/// An attestable form: whitespace and ANSI escapes cannot hide a match,
/// and a token's surrounding punctuation does not prevent one.
fn evidence_hashes(output: &str) -> (std::collections::HashSet<[u8; 32]>, bool) {
    let mut cut = output.len().min(MAX_EVIDENCE_OUTPUT_BYTES);
    while !output.is_char_boundary(cut) {
        cut -= 1;
    }
    let mut truncated = cut < output.len();
    let text = strip_ansi(&output[..cut]).replace("\r\n", "\n");
    let mut hashes = std::collections::HashSet::new();
    let mut add = |piece: &str| {
        if !piece.is_empty() && hashes.len() < MAX_EVIDENCE_HASHES {
            hashes.insert(*blake3::hash(piece.as_bytes()).as_bytes());
        } else if !piece.is_empty() {
            truncated = true;
        }
    };
    for line in text.split(['\n', '\r']) {
        add(line.trim());
        for token in line.split_whitespace() {
            add(token);
            add(token.trim_matches(|c: char| !c.is_alphanumeric()));
        }
    }
    (hashes, truncated)
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // CSI: ESC [ ... final byte in @..~; other escapes: one char.
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            } else {
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

impl CommandEvidenceV1 {
    /// Whether `value` is a whole token or a whole line of this output.
    pub(crate) fn contains(&self, value: &str) -> bool {
        let value = value.trim();
        !value.is_empty() && self.hashes.contains(blake3::hash(value.as_bytes()).as_bytes())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlanStepStateV1 {
    Pending,
    InProgress,
    Completed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NativePlanStepV1 {
    pub(crate) text: String,
    pub(crate) state: PlanStepStateV1,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ActionStateV1 {
    Running,
    Done,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecentActionV1 {
    #[serde(skip)]
    id: String,
    pub(crate) label: String,
    pub(crate) state: ActionStateV1,
}

/// One task's activity so far: what the live card shows, and what the
/// Journal keeps of a turn once it ends.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TaskActivityV1 {
    /// When the first activity arrived (seconds).
    pub(crate) since: i64,
    /// When the latest activity arrived (seconds): how long the turn has
    /// been quiet (R3's watchdog; quiet is not failure).
    #[serde(default)]
    pub(crate) last_at: i64,
    /// Every action that began.
    pub(crate) actions: u32,
    pub(crate) commands: u32,
    pub(crate) failed_commands: u32,
    /// Changed paths, relative to the task's folder where they are inside
    /// it, at most `MAX_TRACKED_FILES`.
    pub(crate) files: Vec<String>,
    /// Distinct changed paths, including those not kept.
    pub(crate) files_changed: u32,
    pub(crate) plan: Vec<NativePlanStepV1>,
    pub(crate) recent: VecDeque<RecentActionV1>,
    /// The harness compacted the session's context during this turn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) compacted: bool,
    /// Actions refused for want of an approval, and the first few labels.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) denied: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) denied_labels: Vec<String>,
    /// The turn's calls to Maris's collaboration tools, in order. Not part
    /// of the live card: the collaboration reads them at the turn's end.
    #[serde(skip)]
    pub(crate) collaboration_calls: Vec<(String, serde_json::Value)>,
    /// The turn's command invocations, as attestation evidence (hashes only).
    #[serde(skip)]
    pub(crate) command_evidence: Vec<CommandEvidenceV1>,
    #[serde(skip)]
    open: HashMap<String, bool>,
    #[serde(skip)]
    seen_files: std::collections::HashSet<String>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

fn bounded(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
    let mut out: String = line.chars().take(MAX_LABEL_CHARS).collect();
    if line.chars().count() > MAX_LABEL_CHARS || text.trim().lines().count() > 1 {
        out.push('…');
    }
    out
}

/// `path` relative to `workspace` when inside it; otherwise its file name
/// only, so nothing outside the folder is named.
pub(crate) fn display_path(path: &Path, workspace: Option<&Path>) -> String {
    if let Some(relative) = workspace.and_then(|workspace| path.strip_prefix(workspace).ok()) {
        if !relative.as_os_str().is_empty() {
            return relative.to_string_lossy().replace('\\', "/");
        }
    }
    if path.is_relative() && !path.components().any(|part| part == std::path::Component::ParentDir) {
        return path.to_string_lossy().replace('\\', "/");
    }
    path.file_name()
        .map(|name| format!("…/{}", name.to_string_lossy()))
        .unwrap_or_else(|| "…".into())
}

impl TaskActivityV1 {
    pub(crate) fn new(since: i64) -> Self {
        Self {
            since,
            last_at: since,
            ..Self::default()
        }
    }

    /// Folds one reported fact in. `workspace` makes paths relative.
    pub(crate) fn apply(&mut self, activity: NativeActivityV1, workspace: Option<&Path>) {
        self.last_at = self.last_at.max(crate::storage::now_ts());
        match activity {
            NativeActivityV1::Plan(steps) => {
                self.plan = steps
                    .into_iter()
                    .filter(|step| !step.text.trim().is_empty())
                    .take(MAX_PLAN_STEPS)
                    .map(|step| NativePlanStepV1 {
                        text: bounded(&step.text),
                        state: step.state,
                    })
                    .collect();
            }
            NativeActivityV1::Started { id, label, command } => {
                if self.open.contains_key(&id) || self.recent.iter().any(|action| action.id == id) {
                    return;
                }
                self.actions = self.actions.saturating_add(1);
                if command {
                    self.commands = self.commands.saturating_add(1);
                }
                if self.open.len() < MAX_TRACKED_ACTIONS {
                    self.open.insert(id.clone(), command);
                }
                self.recent.push_back(RecentActionV1 {
                    id,
                    label: bounded(&label),
                    state: ActionStateV1::Running,
                });
                while self.recent.len() > RECENT_ACTIONS {
                    self.recent.pop_front();
                }
            }
            NativeActivityV1::Finished { id, failed } => {
                let Some(command) = self.open.remove(&id) else {
                    return;
                };
                if failed && command {
                    self.failed_commands = self.failed_commands.saturating_add(1);
                }
                if let Some(action) = self.recent.iter_mut().find(|action| action.id == id) {
                    action.state = if failed {
                        ActionStateV1::Failed
                    } else {
                        ActionStateV1::Done
                    };
                }
            }
            NativeActivityV1::Compacted => self.compacted = true,
            NativeActivityV1::CollaborationCall { tool, arguments } => {
                let fits = serde_json::to_vec(&arguments).is_ok_and(|bytes| bytes.len() <= MAX_CALL_BYTES);
                if fits && self.collaboration_calls.len() < MAX_COLLABORATION_CALLS {
                    self.collaboration_calls.push((tool, arguments));
                }
            }
            NativeActivityV1::CommandOutput { invocation, command, exit, failed, output } => {
                // One invocation once: a second report of the same native id
                // is the same run; another id of the same command is another.
                if self.command_evidence.len() >= MAX_EVIDENCE_INVOCATIONS
                    || self.command_evidence.iter().any(|evidence| evidence.native_id == invocation)
                {
                    return;
                }
                let (hashes, truncated) = evidence_hashes(&output);
                let mut command = command;
                if command.len() > MAX_EVIDENCE_COMMAND_BYTES {
                    // Too long to match a quoted command exactly: kept empty.
                    command.clear();
                }
                self.command_evidence.push(CommandEvidenceV1 {
                    ordinal: self.command_evidence.len() as u32 + 1,
                    reference: blake3::hash(invocation.as_bytes()).to_hex()[..12].to_owned(),
                    command,
                    exit,
                    failed,
                    truncated,
                    native_id: invocation,
                    hashes,
                });
            }
            NativeActivityV1::Denied { label } => {
                self.denied = self.denied.saturating_add(1);
                let label = bounded(&label);
                if self.denied_labels.len() < MAX_DENIED_LABELS && !self.denied_labels.contains(&label) {
                    self.denied_labels.push(label);
                }
            }
            NativeActivityV1::FilesChanged(paths) => {
                for path in paths {
                    let shown = display_path(&path, workspace);
                    if self.seen_files.len() >= MAX_TRACKED_ACTIONS && !self.seen_files.contains(&shown) {
                        continue;
                    }
                    if self.seen_files.insert(shown.clone()) {
                        self.files_changed = self.files_changed.saturating_add(1);
                        if self.files.len() < MAX_TRACKED_FILES {
                            self.files.push(shown);
                        }
                    }
                }
            }
        }
    }

    /// The commands its harness reported starting and never reported
    /// finishing: how many, and the labels of those still among the recent
    /// actions. A Codex command run in the background (unified exec) is
    /// one: it outlives an interrupted turn and even the app-server (X4).
    pub(crate) fn unfinished_commands(&self) -> (usize, Vec<String>) {
        let count = self.open.values().filter(|command| **command).count();
        let labels = self
            .recent
            .iter()
            .filter(|action| self.open.get(&action.id) == Some(&true))
            .map(|action| action.label.clone())
            .collect();
        (count, labels)
    }

    /// The step the Agent says it is on: the first in progress, else the
    /// first pending.
    #[cfg(test)]
    pub(crate) fn current_step(&self) -> Option<&str> {
        self.plan
            .iter()
            .find(|step| step.state == PlanStepStateV1::InProgress)
            .or_else(|| self.plan.iter().find(|step| step.state == PlanStepStateV1::Pending))
            .map(|step| step.text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(id: &str, label: &str, command: bool) -> NativeActivityV1 {
        NativeActivityV1::Started {
            id: id.into(),
            label: label.into(),
            command,
        }
    }

    #[test]
    fn activity_counts_pairs_and_keeps_only_the_last_three_actions() {
        let mut activity = TaskActivityV1::new(10);
        activity.apply(started("1", "npm test", true), None);
        activity.apply(started("1", "npm test", true), None);
        activity.apply(NativeActivityV1::Finished { id: "1".into(), failed: true }, None);
        activity.apply(NativeActivityV1::Finished { id: "1".into(), failed: true }, None);
        activity.apply(started("2", "Read web/a.js", false), None);
        activity.apply(started("3", "ls\nrm -rf x", true), None);
        activity.apply(started("4", &"x".repeat(400), false), None);
        // An end nobody started is ignored.
        activity.apply(NativeActivityV1::Finished { id: "9".into(), failed: true }, None);
        assert_eq!((activity.actions, activity.commands, activity.failed_commands), (4, 2, 1));
        let labels: Vec<_> = activity.recent.iter().map(|action| action.label.clone()).collect();
        assert_eq!(labels.len(), 3);
        assert_eq!(labels[0], "Read web/a.js");
        assert_eq!(labels[1], "ls…");
        assert_eq!(labels[2].chars().count(), MAX_LABEL_CHARS + 1);
        assert_eq!(activity.since, 10);
        // A compaction is recorded, and is no action.
        assert!(!activity.compacted);
        activity.apply(NativeActivityV1::Compacted, None);
        assert!(activity.compacted);
        assert_eq!(activity.actions, 4);
    }

    #[test]
    fn refused_approvals_are_counted_and_a_few_labels_kept() {
        let mut activity = TaskActivityV1::new(0);
        for label in ["git add work", "git add work", "git commit -qm x\nmore", "curl a", "curl b"] {
            activity.apply(NativeActivityV1::Denied { label: label.into() }, None);
        }
        assert_eq!(activity.denied, 5);
        assert_eq!(activity.denied_labels, vec!["git add work", "git commit -qm x…", "curl a"]);
        assert_eq!(activity.actions, 0, "a refusal is reported, not counted as an action");
    }

    #[test]
    fn command_evidence_keeps_hashes_of_whole_tokens_and_lines_per_invocation() {
        let mut activity = TaskActivityV1::new(0);
        let run = |id: &str, output: &str| NativeActivityV1::CommandOutput {
            invocation: id.into(),
            command: "shasum -a 256 data.bin".into(),
            exit: Some(0),
            failed: false,
            output: output.into(),
        };
        activity.apply(run("c1", "\u{1b}[32m9d844d12ab  data.bin\u{1b}[0m\r\nT=801, Q=69\n"), None);
        // The same invocation reported again is not a second run; another
        // id of the same command is.
        activity.apply(run("c1", "other"), None);
        activity.apply(run("c2", "ffff0000"), None);
        assert_eq!(activity.command_evidence.len(), 2);
        let (first, second) = (&activity.command_evidence[0], &activity.command_evidence[1]);
        assert_eq!((first.ordinal, second.ordinal), (1, 2));
        assert_ne!(first.reference, second.reference);
        assert!(first.contains("9d844d12ab") && first.contains("T=801") && first.contains("9d844d12ab  data.bin"));
        assert!(first.contains("T=801,") && first.contains("Q=69"));
        assert!(!first.contains("9d844d1") && !first.contains("801, Q"), "whole tokens and lines only");
        assert!(!first.contains("other"), "the repeat report changed nothing");
        assert!(second.contains("ffff0000") && !second.contains("9d844d12ab"));
        // No output text is kept, and none reaches the live card.
        let shown = serde_json::to_string(&activity).unwrap();
        assert!(!shown.contains("9d844d12ab") && !shown.contains("shasum"));
        assert!(!format!("{first:?}").contains("9d844d12ab"));
        // Bounded, and marked when the output was cut.
        activity.apply(run("c3", &"x ".repeat(MAX_EVIDENCE_OUTPUT_BYTES)), None);
        assert!(activity.command_evidence[2].truncated);
    }

    #[test]
    fn collaboration_calls_are_kept_in_order_and_bounded() {
        let mut activity = TaskActivityV1::new(0);
        let call = |tool: &str, arguments| NativeActivityV1::CollaborationCall { tool: tool.into(), arguments };
        activity.apply(call("message", serde_json::json!({"to": "web", "subject": "s", "body": "b"})), None);
        activity.apply(call("summary", serde_json::json!({"done": "x".repeat(MAX_CALL_BYTES)})), None);
        for _ in 0..MAX_COLLABORATION_CALLS + 4 {
            activity.apply(call("read", serde_json::json!({})), None);
        }
        assert_eq!(activity.collaboration_calls.len(), MAX_COLLABORATION_CALLS);
        assert_eq!(activity.collaboration_calls[0].0, "message");
        assert!(activity.collaboration_calls.iter().all(|(tool, _)| tool != "summary"), "an oversized call is not kept");
        // Never on the live card.
        assert!(!serde_json::to_string(&activity).unwrap().contains("message"));
    }

    #[test]
    fn changed_paths_are_relative_distinct_and_bounded() {
        let workspace = Path::new("/w/web");
        let mut activity = TaskActivityV1::new(0);
        activity.apply(
            NativeActivityV1::FilesChanged(vec![
                PathBuf::from("/w/web/src/a.js"),
                PathBuf::from("/w/web/src/a.js"),
                PathBuf::from("src/b.js"),
                PathBuf::from("/etc/hosts"),
                PathBuf::from("../api/x.py"),
            ]),
            Some(workspace),
        );
        assert_eq!(activity.files, vec!["src/a.js", "src/b.js", "…/hosts", "…/x.py"]);
        let many = (0..80).map(|index| PathBuf::from(format!("/w/web/f{index}"))).collect();
        activity.apply(NativeActivityV1::FilesChanged(many), Some(workspace));
        assert_eq!(activity.files.len(), MAX_TRACKED_FILES);
        assert_eq!(activity.files_changed, 84);
    }

    #[test]
    fn the_current_step_is_the_one_in_progress() {
        let mut activity = TaskActivityV1::new(0);
        let step = |text: &str, state| NativePlanStepV1 { text: text.into(), state };
        activity.apply(
            NativeActivityV1::Plan(vec![
                step("read", PlanStepStateV1::Completed),
                step("edit", PlanStepStateV1::Pending),
                step("", PlanStepStateV1::InProgress),
            ]),
            None,
        );
        assert_eq!(activity.plan.len(), 2);
        assert_eq!(activity.current_step(), Some("edit"));
        activity.apply(
            NativeActivityV1::Plan(vec![step("read", PlanStepStateV1::Completed), step("test", PlanStepStateV1::InProgress)]),
            None,
        );
        assert_eq!(activity.current_step(), Some("test"));
    }
}
