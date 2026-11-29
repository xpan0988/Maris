//! What an Agent publishes to a collaboration in a turn: its acts (a
//! message, a summary, a wait, a plan), whichever binding carried them
//! (`docs/research/agent-collaboration-links.md`):
//!
//! - **text** (every provider): the fenced `pastey-*` blocks that end its
//!   final reply. Only blocks at the very end count, so a block an Agent
//!   quotes in its prose is never taken for one it sent;
//! - **tools** (where Maris's collaboration MCP tools run): calls to
//!   `message`, `summary`, `wait` and `plan` during the turn, as its own
//!   harness reported them. Each call is checked here when it is made, so a
//!   refused one can be corrected within the turn, and again, identically,
//!   when the turn ends.
//!
//! Both produce one `PublishedBlocksV1` under the same per-turn rules, which
//! the collaboration then takes at the turn's end. The sender is never read
//! from an act: it is the task Maris ran. This module checks only the acts'
//! own form; whether `to` names a member is the collaboration's decision.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::renders_faithfully;

pub(crate) const MAX_PUBLISHED_MESSAGES: usize = 3;
/// A message's body (after its subject line). Small enough that every block
/// a turn may publish fits one task output with room to spare.
pub(crate) const MAX_MESSAGE_BODY_BYTES: usize = 4 * 1024;
pub(crate) const MAX_SUMMARY_BYTES: usize = 2 * 1024;
pub(crate) const MAX_SUBJECT_CHARS: usize = 200;
const MAX_ALIAS_CHARS: usize = 32;

const MESSAGE_FENCE: &str = "```pastey-message";
const SUMMARY_FENCE: &str = "```pastey-summary";
const WAIT_FENCE: &str = "```pastey-wait";
const PLAN_FENCE: &str = "```pastey-plan";
const ATTEST_FENCE: &str = "```pastey-attest";
/// Attestations one turn may ask for.
pub(crate) const MAX_ATTESTS: usize = 3;
/// A value Maris can attest: one line, long enough to mean something.
pub(crate) const MIN_ATTEST_CHARS: usize = 4;
pub(crate) const MAX_ATTEST_CHARS: usize = 200;
/// The quoted command of an attestation.
pub(crate) const MAX_ATTEST_COMMAND_BYTES: usize = 4 * 1024;
/// A plan block's bound: a whole proposal of up to 30 tasks.
pub(crate) const MAX_PLAN_BYTES: usize = 6 * 1024;
/// A declared wait lasts at least this and at most a day (minutes).
pub(crate) const MIN_WAIT_MINUTES: u32 = 5;
pub(crate) const MAX_WAIT_MINUTES: u32 = 24 * 60;
pub(crate) const DEFAULT_WAIT_MINUTES: u32 = 120;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishedMessageV1 {
    /// A member alias or `user`, as the Agent wrote it.
    pub(crate) to: String,
    pub(crate) subject: String,
    pub(crate) body: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishedSummaryV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) done: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) decisions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) open: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) next: Option<String>,
}

/// A member declaring that it cannot go on until `on` (a member or `user`)
/// answers or delivers `reason`; it ends its turn and waits at most
/// `minutes` (R3 liveness).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishedWaitV1 {
    pub(crate) on: String,
    pub(crate) reason: String,
    pub(crate) minutes: u32,
}

/// A `pastey-plan` block as the Agent wrote it (R5): the collaboration
/// reads it; here it is only bounded and checked for faithful rendering.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishedPlanV1 {
    pub(crate) info: String,
    pub(crate) body: String,
}

/// A member asking Maris to attest that `value` appeared in the output its
/// own harness reported for `command`, run in the same turn. What it asks
/// is checked against observed output; whether the value is right is not.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishedAttestV1 {
    pub(crate) value: String,
    /// The command exactly as the member ran it (or the inner command of a
    /// shell wrapper the harness added).
    pub(crate) command: String,
}

/// The blocks one final reply published, and why any were not taken.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishedBlocksV1 {
    pub(crate) messages: Vec<PublishedMessageV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) summary: Option<PublishedSummaryV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) wait: Option<PublishedWaitV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plan: Option<PublishedPlanV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) attests: Vec<PublishedAttestV1>,
    /// Plain-language reasons, one per block (or rule) that was refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) problems: Vec<String>,
}

/// One act a member publishes, whichever binding carried it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ActV1 {
    Message(PublishedMessageV1),
    Summary(PublishedSummaryV1),
    Wait(PublishedWaitV1),
    Plan(PublishedPlanV1),
    Attest(PublishedAttestV1),
}

impl PublishedBlocksV1 {
    pub(crate) fn is_empty(&self) -> bool {
        self.messages.is_empty()
            && self.summary.is_none()
            && self.wait.is_none()
            && self.plan.is_none()
            && self.attests.is_empty()
            && self.problems.is_empty()
    }

    /// Why one more act of `kind` is over this turn's rules, if it is.
    fn over_limit(&self, kind: KindV1) -> Option<String> {
        match kind {
            KindV1::Plan if self.plan.is_some() => {
                Some("a reply may carry only one plan block; later ones were ignored".into())
            }
            KindV1::Wait if self.wait.is_some() => {
                Some("a reply may declare only one wait; later ones were ignored".into())
            }
            KindV1::Summary if self.summary.is_some() => {
                Some("a reply may carry only one summary; later ones were ignored".into())
            }
            KindV1::Message if self.messages.len() == MAX_PUBLISHED_MESSAGES => Some(format!(
                "a reply may carry at most {MAX_PUBLISHED_MESSAGES} messages; later ones were ignored"
            )),
            KindV1::Attest if self.attests.len() == MAX_ATTESTS => Some(format!(
                "a turn may ask for at most {MAX_ATTESTS} attestations; later ones were ignored"
            )),
            _ => None,
        }
    }

    /// Adds `act` under the per-turn rules (at most 3 messages, one
    /// summary, one wait, one plan).
    fn add(&mut self, act: ActV1) {
        if let Some(problem) = self.over_limit(act.kind()) {
            self.problems.push(problem);
            return;
        }
        match act {
            ActV1::Message(message) => self.messages.push(message),
            ActV1::Summary(summary) => self.summary = Some(summary),
            ActV1::Wait(wait) => self.wait = Some(wait),
            ActV1::Plan(plan) => self.plan = Some(plan),
            ActV1::Attest(attest) => self.attests.push(attest),
        }
    }

    /// Adds `act` unless this turn already took it word for word through
    /// the other binding (an Agent that called a tool and also wrote the
    /// block).
    fn add_once(&mut self, act: ActV1) {
        let duplicate = match &act {
            ActV1::Message(message) => self.messages.contains(message),
            ActV1::Summary(summary) => self.summary.as_ref() == Some(summary),
            ActV1::Wait(wait) => self.wait.as_ref() == Some(wait),
            ActV1::Plan(plan) => self.plan.as_ref() == Some(plan),
            ActV1::Attest(attest) => self.attests.contains(attest),
        };
        if !duplicate {
            self.add(act);
        }
    }

    /// The acts of `other` (another binding's), then its problems, added to
    /// these.
    fn merge(&mut self, other: PublishedBlocksV1) {
        let already = self.messages.clone();
        for message in other.messages {
            if already.contains(&message) {
                continue;
            }
            self.add(ActV1::Message(message));
        }
        if let Some(summary) = other.summary {
            self.add_once(ActV1::Summary(summary));
        }
        if let Some(wait) = other.wait {
            self.add_once(ActV1::Wait(wait));
        }
        if let Some(plan) = other.plan {
            self.add_once(ActV1::Plan(plan));
        }
        for attest in other.attests {
            self.add_once(ActV1::Attest(attest));
        }
        self.problems.extend(other.problems);
    }
}

impl ActV1 {
    fn kind(&self) -> KindV1 {
        match self {
            Self::Message(_) => KindV1::Message,
            Self::Summary(_) => KindV1::Summary,
            Self::Wait(_) => KindV1::Wait,
            Self::Plan(_) => KindV1::Plan,
            Self::Attest(_) => KindV1::Attest,
        }
    }
}

/// One fenced block found in the reply, by byte range.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KindV1 {
    Message,
    Summary,
    Wait,
    Plan,
    Attest,
}

struct BlockV1<'a> {
    start: usize,
    end: usize,
    kind: KindV1,
    info: &'a str,
    body: &'a str,
}

/// The length of the backtick run that starts `line`.
fn backticks(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b'`').count()
}

/// A block being read: where it starts, its kind and info, how many
/// backticks opened it, and how many fenced code blocks inside it are open.
struct OpenBlockV1<'a> {
    start: usize,
    body_start: usize,
    kind: KindV1,
    info: &'a str,
    fence: usize,
    nested: usize,
}

/// Every `pastey-*` block that opens at the start of a line with three or
/// more backticks and closes with a line of only backticks.
///
/// A body may quote fenced code (P01: a message carrying a source file was
/// cut at the code's closing fence and dropped). With an opening fence of
/// four or more backticks, only a line of at least that many closes the
/// block. With three, a fence that names a language (```` ```python ````)
/// opens a nested block, and the bare ```` ``` ```` after it closes that,
/// not the message.
fn blocks(text: &str) -> Vec<BlockV1<'_>> {
    let mut found = Vec::new();
    let mut offset = 0;
    let mut open: Option<OpenBlockV1<'_>> = None;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let bare = line.trim_end_matches(['\n', '\r']);
        let ticks = backticks(bare);
        match open.as_mut() {
            None => {
                if ticks < 3 {
                    continue;
                }
                let tagged = &bare[ticks - 3..];
                let (kind, rest) = if let Some(rest) = tagged.strip_prefix(MESSAGE_FENCE) {
                    (KindV1::Message, rest)
                } else if let Some(rest) = tagged.strip_prefix(SUMMARY_FENCE) {
                    (KindV1::Summary, rest)
                } else if let Some(rest) = tagged.strip_prefix(WAIT_FENCE) {
                    (KindV1::Wait, rest)
                } else if let Some(rest) = tagged.strip_prefix(PLAN_FENCE) {
                    (KindV1::Plan, rest)
                } else if let Some(rest) = tagged.strip_prefix(ATTEST_FENCE) {
                    (KindV1::Attest, rest)
                } else {
                    continue;
                };
                // `pastey-messages` or similar is not this fence.
                if rest.is_empty() || rest.starts_with([' ', '\t']) {
                    open = Some(OpenBlockV1 {
                        start,
                        body_start: offset,
                        kind,
                        info: rest.trim(),
                        fence: ticks,
                        nested: 0,
                    });
                }
            }
            Some(block) => {
                let only_ticks = ticks >= 3 && bare[ticks..].trim().is_empty();
                let closes = if block.fence > 3 {
                    only_ticks && ticks >= block.fence
                } else if only_ticks && block.nested > 0 {
                    block.nested -= 1;
                    false
                } else if only_ticks {
                    true
                } else {
                    if ticks == 3 {
                        // A fence with a language opens quoted code.
                        block.nested += 1;
                    }
                    false
                };
                if closes {
                    let body = text[block.body_start..start].trim_end_matches(['\n', '\r']);
                    found.push(BlockV1 {
                        start: block.start,
                        end: offset,
                        kind: block.kind,
                        info: block.info,
                        body,
                    });
                    open = None;
                }
            }
        }
    }
    found
}

/// The run of blocks that ends the reply: each followed only by whitespace
/// up to the next block, and the last by whitespace to the end.
fn trailing<'a>(text: &str, found: Vec<BlockV1<'a>>) -> Vec<BlockV1<'a>> {
    let mut tail: Vec<BlockV1<'a>> = Vec::new();
    let mut after = text.len();
    for block in found.into_iter().rev() {
        if !text[block.end..after].trim().is_empty() {
            break;
        }
        after = block.start;
        tail.push(block);
    }
    tail.reverse();
    tail
}

/// Where the blocks that end `text` begin, if it ends with any.
pub(super) fn trailing_blocks_start(text: &str) -> Option<usize> {
    trailing(text, blocks(text)).first().map(|block| block.start)
}

fn valid_alias(alias: &str) -> bool {
    !alias.is_empty()
        && alias.chars().count() <= MAX_ALIAS_CHARS
        && alias
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn message(block: &BlockV1<'_>) -> Result<PublishedMessageV1, String> {
    let to = block
        .info
        .split_whitespace()
        .find_map(|part| part.strip_prefix("to="))
        .ok_or("a message names no recipient (`to=`)")?;
    let (first, rest) = block.body.split_once('\n').unwrap_or((block.body, ""));
    let subject = first
        .strip_prefix("subject:")
        .map(str::trim)
        .filter(|subject| !subject.is_empty())
        .ok_or("a message has no `subject:` line")?;
    message_of(to, subject, rest)
}

/// A message's own rules, however it was written.
fn message_of(to: &str, subject: &str, body: &str) -> Result<PublishedMessageV1, String> {
    if !valid_alias(to) {
        return Err(format!("a message's recipient \"{to}\" is not a member alias"));
    }
    let subject = subject.trim();
    if subject.is_empty() {
        return Err("a message has no subject".into());
    }
    if subject.contains('\n') {
        return Err("a message's subject is more than one line".into());
    }
    if subject.chars().count() > MAX_SUBJECT_CHARS {
        return Err(format!("a message's subject is over {MAX_SUBJECT_CHARS} characters"));
    }
    let body = body.trim_matches(['\n', '\r']).to_owned();
    if body.trim().is_empty() {
        return Err("a message has no body".into());
    }
    if body.len() > MAX_MESSAGE_BODY_BYTES {
        return Err(format!(
            "a message to {to} is {} bytes, over {MAX_MESSAGE_BODY_BYTES}",
            body.len()
        ));
    }
    Ok(PublishedMessageV1 {
        to: to.to_owned(),
        subject: subject.to_owned(),
        body,
    })
}

/// The field a summary line starts, accepting the light decoration Agents
/// add ("- done:", "**done:**").
fn summary_field(line: &str) -> Option<(&'static str, &str)> {
    let line = line.trim_start().trim_start_matches(['-', '*', '\u{2022}']).trim_start();
    let line = line.trim_start_matches('*');
    for field in ["done", "decisions", "open", "next"] {
        let Some(rest) = line.get(..field.len()) else {
            continue;
        };
        if !rest.eq_ignore_ascii_case(field) {
            continue;
        }
        let rest = line[field.len()..].trim_start_matches('*');
        if let Some(value) = rest.strip_prefix(':') {
            return Some((field, value.trim_start_matches('*').trim()));
        }
    }
    None
}

fn summary(block: &BlockV1<'_>) -> Result<PublishedSummaryV1, String> {
    if !block.info.is_empty() {
        return Err("a summary block takes no attributes".into());
    }
    if block.body.len() > MAX_SUMMARY_BYTES {
        return Err(format!(
            "a summary is {} bytes, over {MAX_SUMMARY_BYTES}",
            block.body.len()
        ));
    }
    let mut fields: Vec<(&'static str, String)> = Vec::new();
    for line in block.body.lines() {
        if let Some((field, value)) = summary_field(line) {
            fields.push((field, value.to_owned()));
        } else if let Some((_, value)) = fields.last_mut() {
            // A continuation of the field above.
            if !line.trim().is_empty() {
                if !value.is_empty() {
                    value.push('\n');
                }
                value.push_str(line.trim());
            }
        }
    }
    summary_of(fields)
}

/// A summary from its fields: each of done, decisions, open and next at
/// most once (repeated lines are joined), and at least one of them.
fn summary_of(fields: Vec<(&'static str, String)>) -> Result<PublishedSummaryV1, String> {
    let mut summary = PublishedSummaryV1::default();
    for (field, value) in fields {
        if value.is_empty() {
            continue;
        }
        let slot = match field {
            "done" => &mut summary.done,
            "decisions" => &mut summary.decisions,
            "open" => &mut summary.open,
            _ => &mut summary.next,
        };
        *slot = Some(match slot.take() {
            Some(earlier) => format!("{earlier}\n{value}"),
            None => value,
        });
    }
    if summary == PublishedSummaryV1::default() {
        return Err("a summary has none of done, decisions, open or next".into());
    }
    Ok(summary)
}

/// A duration such as `30m`, `2h` or `1d`, in minutes.
fn minutes(text: &str) -> Option<u32> {
    let text = text.trim();
    let (number, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit())?);
    let number: u32 = number.parse().ok()?;
    let factor = match unit.trim() {
        "m" | "min" | "mins" | "minutes" => 1,
        "h" | "hour" | "hours" => 60,
        "d" | "day" | "days" => 24 * 60,
        _ => return None,
    };
    number.checked_mul(factor)
}

fn wait(block: &BlockV1<'_>) -> Result<PublishedWaitV1, String> {
    let on = block
        .info
        .split_whitespace()
        .find_map(|part| part.strip_prefix("on="))
        .ok_or("a wait names nobody to wait on (`on=`)")?;
    let mut reason = None;
    let mut until = None;
    for line in block.body.lines() {
        let line = line.trim().trim_start_matches(['-', '*']).trim();
        if let Some(value) = line.strip_prefix("for:") {
            reason = Some(value.trim().to_owned());
        } else if let Some(value) = line.strip_prefix("until:") {
            until = Some(value.trim().to_owned());
        }
    }
    wait_of(on, reason, until)
}

/// A wait's own rules, however it was written.
fn wait_of(on: &str, reason: Option<String>, until: Option<String>) -> Result<PublishedWaitV1, String> {
    if !valid_alias(on) {
        return Err(format!("a wait's \"{on}\" is not a member alias"));
    }
    let reason = reason
        .map(|reason| reason.trim().to_owned())
        .filter(|reason| !reason.is_empty())
        .ok_or("a wait has no `for:` line saying what it needs")?;
    if reason.contains('\n') {
        return Err("a wait's `for:` is more than one line".into());
    }
    if reason.chars().count() > MAX_SUBJECT_CHARS {
        return Err(format!("a wait's `for:` is over {MAX_SUBJECT_CHARS} characters"));
    }
    let minutes = match until {
        None => DEFAULT_WAIT_MINUTES,
        Some(text) => minutes(&text)
            .ok_or_else(|| format!("a wait's `until: {text}` is not a duration like 30m, 2h or 1d"))?
            .clamp(MIN_WAIT_MINUTES, MAX_WAIT_MINUTES),
    };
    Ok(PublishedWaitV1 { on: on.to_owned(), reason, minutes })
}

/// The blocks that end `text`, checked against the block rules. Blocks that
/// break a rule are left out, each with its reason.
pub(crate) fn extract(text: &str) -> PublishedBlocksV1 {
    let found = blocks(text);
    let total = found.len();
    let tail = trailing(text, found);
    let mut published = PublishedBlocksV1::default();
    if tail.len() < total {
        published
            .problems
            .push("a block that was not at the end of the reply was ignored, so nothing in it was delivered".into());
    }
    for block in &tail {
        if !renders_faithfully(block.info) || !renders_faithfully(block.body) {
            published
                .problems
                .push("a block contains characters that could hide what it says".into());
            continue;
        }
        if let Some(problem) = published.over_limit(block.kind) {
            published.problems.push(problem);
            continue;
        }
        let act = match block.kind {
            KindV1::Plan => plan_of(block.info, block.body).map(ActV1::Plan),
            KindV1::Wait => wait(block).map(ActV1::Wait),
            KindV1::Summary => summary(block).map(ActV1::Summary),
            KindV1::Message => message(block).map(ActV1::Message),
            KindV1::Attest => attest(block).map(ActV1::Attest),
        };
        match act {
            Ok(act) => published.add(act),
            Err(problem) => published.problems.push(problem),
        }
    }
    published
}

fn attest(block: &BlockV1<'_>) -> Result<PublishedAttestV1, String> {
    let mut value = None;
    let mut command = None;
    for line in block.body.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("value:") {
            value = Some(rest.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix("command:") {
            command = Some(rest.trim().to_owned());
        }
    }
    attest_of(value.as_deref().unwrap_or(""), command.as_deref().unwrap_or(""))
}

/// An attestation request's own rules, however it was written.
fn attest_of(value: &str, command: &str) -> Result<PublishedAttestV1, String> {
    let value = value.trim();
    let command = command.trim();
    if value.contains('\n') {
        return Err("an attested value is one line".into());
    }
    let chars = value.chars().count();
    if !(MIN_ATTEST_CHARS..=MAX_ATTEST_CHARS).contains(&chars) {
        return Err(format!("an attested value is {MIN_ATTEST_CHARS} to {MAX_ATTEST_CHARS} characters"));
    }
    if command.is_empty() {
        return Err("an attestation names the command whose output holds the value (`command`)".into());
    }
    if command.len() > MAX_ATTEST_COMMAND_BYTES {
        return Err(format!("an attestation's command is over {MAX_ATTEST_COMMAND_BYTES} bytes"));
    }
    Ok(PublishedAttestV1 { value: value.to_owned(), command: command.to_owned() })
}

/// A plan act's bound; its content is the collaboration's to read.
fn plan_of(info: &str, body: &str) -> Result<PublishedPlanV1, String> {
    if body.len() > MAX_PLAN_BYTES {
        return Err(format!("a plan block is {} bytes, over {MAX_PLAN_BYTES}", body.len()));
    }
    Ok(PublishedPlanV1 { info: info.to_owned(), body: body.to_owned() })
}

/// The MCP server name Maris's collaboration tools run under: Claude Code
/// calls them `mcp__maris__<tool>`, Codex reports `server` `maris`.
pub(crate) const TOOLS_SERVER: &str = "maris";
/// The read-only tool: the member's view of its collaboration.
pub(crate) const READ_TOOL: &str = "read";
/// The argument that starts Maris's own executable as the tools' stdio MCP
/// server, followed by the path of the view it serves.
pub(crate) const TOOLS_SERVER_ARG: &str = "--maris-collaboration-tools";

/// Maris's collaboration tools for one member's turns (the MCP binding):
/// Maris's own executable runs as their stdio MCP server, serving `view`,
/// the member's view Maris writes before each of its turns. Set by Core
/// only, for a member turn of this Host's own collaboration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CollaborationToolsV1 {
    pub(crate) program: std::path::PathBuf,
    pub(crate) view: std::path::PathBuf,
    /// The same server as Claude Code's `--mcp-config` file.
    pub(crate) claude_config: std::path::PathBuf,
}

impl CollaborationToolsV1 {
    pub(crate) fn server_args(&self) -> Vec<String> {
        vec![TOOLS_SERVER_ARG.to_owned(), self.view.to_string_lossy().into_owned()]
    }

    /// Claude Code's `--mcp-config` content for this server.
    pub(crate) fn claude_config_json(&self) -> String {
        serde_json::json!({"mcpServers": {TOOLS_SERVER: {
            "type": "stdio",
            "command": self.program.to_string_lossy(),
            "args": self.server_args(),
        }}})
        .to_string()
    }

    /// Claude Code's `--allowedTools`: Maris's own tools only. `-p` denies
    /// any tool call that would prompt, so without this none would run
    /// (M0); it allows nothing outside the collaboration.
    pub(crate) fn claude_allowed_tools() -> String {
        ACT_TOOLS
            .iter()
            .chain([READ_TOOL].iter())
            .map(|tool| format!("mcp__{TOOLS_SERVER}__{tool}"))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Codex `app-server -c` overrides for this server: this process only,
    /// with `approve`, so a call runs without a client request (M0; Maris
    /// answers none).
    pub(crate) fn codex_overrides(&self) -> Vec<String> {
        let quoted = |text: &str| serde_json::to_string(text).unwrap_or_default();
        vec![
            format!("mcp_servers.{TOOLS_SERVER}.command={}", quoted(&self.program.to_string_lossy())),
            format!(
                "mcp_servers.{TOOLS_SERVER}.args=[{}]",
                self.server_args().iter().map(|arg| quoted(arg)).collect::<Vec<_>>().join(",")
            ),
            format!("mcp_servers.{TOOLS_SERVER}.default_tools_approval_mode=\"approve\""),
        ]
    }
}

/// The collaboration tools that publish an act, by the name an Agent calls.
pub(crate) const ACT_TOOLS: [&str; 5] = ["message", "summary", "wait", "plan", "attest"];

/// The act one call to a collaboration tool publishes, under the same rules
/// as the block it stands for. The MCP server answers the call with this
/// check; the turn's end applies it again to what the harness reported.
pub(crate) fn act_from_call(tool: &str, arguments: &Value) -> Result<ActV1, String> {
    let Some(arguments) = arguments.as_object() else {
        return Err(format!("`{tool}` takes an object of named arguments"));
    };
    for value in arguments.values() {
        match value {
            Value::String(text) if renders_faithfully(text) => {}
            Value::String(_) => return Err("an argument contains characters that could hide what it says".into()),
            Value::Null => {}
            _ => return Err("every argument is text".into()),
        }
    }
    let text = |key: &str| arguments.get(key).and_then(Value::as_str).filter(|value| !value.trim().is_empty());
    let known = |keys: &[&str]| match arguments.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(key) => Err(format!("`{tool}` has no argument `{key}`")),
        None => Ok(()),
    };
    match tool {
        "message" => {
            known(&["to", "subject", "body"])?;
            let to = text("to").ok_or("a message names no recipient (`to`)")?;
            let subject = text("subject").ok_or("a message has no subject")?;
            message_of(to, subject, text("body").unwrap_or("")).map(ActV1::Message)
        }
        "summary" => {
            known(&["done", "decisions", "open", "next"])?;
            let fields: Vec<(&'static str, String)> = ["done", "decisions", "open", "next"]
                .into_iter()
                .filter_map(|field| text(field).map(|value| (field, value.trim().to_owned())))
                .collect();
            let bytes: usize = fields.iter().map(|(field, value)| field.len() + 2 + value.len() + 1).sum();
            if bytes > MAX_SUMMARY_BYTES {
                return Err(format!("a summary is {bytes} bytes, over {MAX_SUMMARY_BYTES}"));
            }
            summary_of(fields).map(ActV1::Summary)
        }
        "wait" => {
            known(&["on", "for", "until"])?;
            let on = text("on").ok_or("a wait names nobody to wait on (`on`)")?;
            wait_of(on, text("for").map(str::to_owned), text("until").map(str::to_owned)).map(ActV1::Wait)
        }
        "plan" => {
            known(&["accept", "plan"])?;
            match (text("accept"), text("plan")) {
                (Some(revision), None) => {
                    if revision.split_whitespace().count() != 1 {
                        return Err("`accept` is one revision, such as r2".into());
                    }
                    plan_of(&format!("accept={}", revision.trim()), "").map(ActV1::Plan)
                }
                (None, Some(plan)) => plan_of("", plan).map(ActV1::Plan),
                _ => Err("a plan call carries either `accept` (a revision such as r2) or `plan` (the plan's lines), not both".into()),
            }
        }
        "attest" => {
            known(&["value", "command"])?;
            attest_of(text("value").unwrap_or(""), text("command").unwrap_or("")).map(ActV1::Attest)
        }
        other => Err(format!("Maris has no collaboration tool `{other}`")),
    }
}

/// What one turn published: the acts its harness reported as calls to the
/// collaboration tools (in order; a call refused by the checks was already
/// answered so during the turn and is left out), then the blocks that end
/// its final reply, under one set of per-turn rules.
pub(crate) fn combine(calls: &[(String, Value)], text: Option<PublishedBlocksV1>) -> Option<PublishedBlocksV1> {
    let mut published = PublishedBlocksV1::default();
    for (tool, arguments) in calls {
        if let Ok(act) = act_from_call(tool, arguments) {
            published.add(act);
        }
    }
    if let Some(text) = text {
        published.merge(text);
    }
    (!published.is_empty()).then_some(published)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str = "```pastey-message to=web\nsubject: Orders API now uses cursors\n\nOrdersTable still sends offset.\n```";

    #[test]
    fn a_wait_is_one_bounded_block_at_the_end() {
        let text = format!("Done for now.\n\n{MESSAGE}\n\n```pastey-wait on=web\nfor: the crate split compiles on your branch\nuntil: 3h\n```\n");
        let blocks = extract(&text);
        assert_eq!(blocks.messages.len(), 1);
        assert_eq!(
            blocks.wait,
            Some(PublishedWaitV1 { on: "web".into(), reason: "the crate split compiles on your branch".into(), minutes: 180 })
        );
        let long = extract("```pastey-wait on=web\nfor: x\nuntil: 9d\n```");
        assert_eq!(long.wait.unwrap().minutes, MAX_WAIT_MINUTES);
        let default = extract("```pastey-wait on=user\nfor: which phone first\n```");
        assert_eq!(default.wait.unwrap().minutes, DEFAULT_WAIT_MINUTES);
        assert!(extract("```pastey-wait\nfor: x\n```").problems[0].contains("on="));
        assert!(extract("```pastey-wait on=web\nuntil: 1h\n```").problems[0].contains("for:"));
        assert!(extract("```pastey-wait on=web\nfor: x\nuntil: soon\n```").problems[0].contains("duration"));
        let two = extract("```pastey-wait on=web\nfor: a\n```\n```pastey-wait on=api\nfor: b\n```");
        assert_eq!(two.wait.unwrap().on, "web");
        assert!(two.problems[0].contains("only one wait"));
    }
    const SUMMARY: &str = "```pastey-summary\ndone: reviewed pagination\nopen: web still uses offset\n```";

    #[test]
    fn a_message_and_a_summary_that_end_the_reply_are_published() {
        let text = format!("Found it.\n\n{MESSAGE}\n\n{SUMMARY}\n");
        let published = extract(&text);
        assert_eq!(published.messages.len(), 1);
        assert_eq!(published.messages[0].to, "web");
        assert_eq!(published.messages[0].subject, "Orders API now uses cursors");
        assert_eq!(published.messages[0].body, "OrdersTable still sends offset.");
        let summary = published.summary.unwrap();
        assert_eq!(summary.done.as_deref(), Some("reviewed pagination"));
        assert_eq!(summary.open.as_deref(), Some("web still uses offset"));
        assert!(published.problems.is_empty());
        assert_eq!(trailing_blocks_start(&text), Some("Found it.\n\n".len()));
    }

    #[test]
    fn kind_is_accepted_and_ignored() {
        let text = MESSAGE.replace("to=web", "to=web kind=info");
        assert_eq!(extract(&text).messages[0].to, "web");
    }

    #[test]
    fn a_block_followed_by_prose_is_not_published() {
        let published = extract(&format!("{MESSAGE}\n\nThanks!"));
        assert!(published.messages.is_empty());
        assert_eq!(published.problems.len(), 1);
        assert_eq!(trailing_blocks_start(&format!("{MESSAGE}\n\nThanks!")), None);
    }

    #[test]
    fn a_reply_without_blocks_publishes_nothing() {
        assert!(extract("GET /health returns status and version.").is_empty());
        assert!(extract("He wrote ```pastey-message to=web``` inline.").is_empty());
    }

    #[test]
    fn decorated_summary_fields_and_continuations_are_read() {
        let text = "x\n\n```pastey-summary\n- **done:** a\n  and b\n- next: c\n```";
        let summary = extract(text).summary.unwrap();
        assert_eq!(summary.done.as_deref(), Some("a\nand b"));
        assert_eq!(summary.next.as_deref(), Some("c"));
    }

    #[test]
    fn broken_blocks_are_refused_with_a_reason() {
        let cases = [
            MESSAGE.replace("to=web", "to=Web Team"),
            MESSAGE.replace("subject: Orders API now uses cursors\n", ""),
            MESSAGE.replace("to=web", ""),
            "x\n\n```pastey-summary\nAll good.\n```".to_owned(),
            MESSAGE.replace("OrdersTable", "Orders\u{202e}Table"),
        ];
        for text in cases {
            let published = extract(&text);
            assert!(published.messages.is_empty() && published.summary.is_none(), "{text}");
            assert_eq!(published.problems.len(), 1, "{text}");
        }
    }

    #[test]
    fn a_tool_call_publishes_the_same_act_as_its_block_under_the_same_rules() {
        use serde_json::json;
        let call = |tool: &str, arguments: Value| (tool.to_owned(), arguments);
        // The same message, summary and wait, by call and by block.
        let calls = [
            call("message", json!({"to": "web", "subject": "Orders API now uses cursors", "body": "OrdersTable still sends offset."})),
            call("summary", json!({"done": "cursor pagination", "next": "web's table"})),
            call("wait", json!({"on": "web", "for": "the table change", "until": "3h"})),
            call("plan", json!({"accept": "r2"})),
        ];
        let by_calls = combine(&calls, None).unwrap();
        let text = format!(
            "Done.\n\n{MESSAGE}\n\n```pastey-summary\ndone: cursor pagination\nnext: web's table\n```\n\n```pastey-wait on=web\nfor: the table change\nuntil: 3h\n```\n\n```pastey-plan accept=r2\n```\n"
        );
        let by_blocks = extract(&text);
        assert_eq!(by_calls, by_blocks);
        // Both bindings in one turn: what was taken by a call is not taken
        // again from the block; the per-turn bounds count both.
        let both = combine(&calls, Some(by_blocks.clone())).unwrap();
        assert_eq!(both, by_blocks);
        let more = [MESSAGE.replace("Orders", "Users"), MESSAGE.replace("Orders", "Carts"), MESSAGE.replace("Orders", "Bills")].join("\n\n");
        let both = combine(&calls, Some(extract(&more))).unwrap();
        assert_eq!(both.messages.len(), MAX_PUBLISHED_MESSAGES);
        assert_eq!(both.problems, vec![format!("a reply may carry at most {MAX_PUBLISHED_MESSAGES} messages; later ones were ignored")]);
        // A refused call publishes nothing at the end (it was answered so
        // during the turn), and is no problem either.
        let refused = [call("message", json!({"to": "Web!", "subject": "s", "body": "b"})), call("read", json!({}))];
        assert!(combine(&refused, None).is_none());
        // The checks a call is answered with.
        let problem = |tool: &str, arguments: Value| act_from_call(tool, &arguments).unwrap_err();
        assert!(problem("message", json!({"to": "web", "subject": "a\nb", "body": "x"})).contains("more than one line"));
        assert!(problem("message", json!({"to": "web", "subject": "s", "body": "x", "cc": "api"})).contains("no argument `cc`"));
        assert!(problem("message", json!({"to": "web", "subject": "s", "body": "x\u{202e}"})).contains("could hide"));
        assert!(problem("summary", json!({"done": 3})).contains("every argument is text"));
        assert!(problem("summary", json!({"done": "x".repeat(MAX_SUMMARY_BYTES)})).contains("over 2048"));
        assert!(problem("plan", json!({"accept": "r2", "plan": "x"})).contains("not both"));
        assert!(problem("wait", json!({"on": "web"})).contains("for:"));
    }

    #[test]
    fn bounds_hold() {
        let long_body = "a".repeat(MAX_MESSAGE_BODY_BYTES + 1);
        let text = format!("```pastey-message to=web\nsubject: s\n\n{long_body}\n```");
        assert_eq!(extract(&text).problems.len(), 1);
        let four = [MESSAGE; 4].join("\n\n");
        let published = extract(&four);
        assert_eq!(published.messages.len(), MAX_PUBLISHED_MESSAGES);
        assert_eq!(published.problems.len(), 1);
        let two = format!("{SUMMARY}\n{SUMMARY}");
        let published = extract(&two);
        assert!(published.summary.is_some());
        assert_eq!(published.problems.len(), 1);
    }

    #[test]
    fn a_long_reply_keeps_its_blocks_whole_when_cut() {
        use super::super::{OpaqueCapabilityPayloadV1, MAX_CAPABILITY_PAYLOAD_BYTES};
        let text = format!("{}\n\n{MESSAGE}\n\n{SUMMARY}\n", "prose ".repeat(5000));
        let output = OpaqueCapabilityPayloadV1::text_output(&text).unwrap();
        assert!(serde_json::to_vec(&output.0).unwrap().len() <= MAX_CAPABILITY_PAYLOAD_BYTES);
        assert_eq!(output.0["truncated"], true);
        let published = output.published_blocks().unwrap();
        assert_eq!(published.messages.len(), 1);
        assert!(published.summary.is_some());
        assert!(published.problems.is_empty());
        // Without blocks, a long reply is cut at its end, as before.
        let plain = OpaqueCapabilityPayloadV1::text_output(&"prose ".repeat(5000)).unwrap();
        assert!(plain.published_blocks().is_none());
        assert!(plain.0["text"].as_str().unwrap().starts_with("prose prose"));
    }

    #[test]
    fn a_user_alias_is_a_recipient_like_any_other() {
        let text = MESSAGE.replace("to=web", "to=user");
        assert_eq!(extract(&text).messages[0].to, "user");
    }

    #[test]
    fn a_message_may_quote_fenced_code() {
        // P01: a message carrying a source file was cut at the code's own
        // closing fence, and the rest dropped as "not at the end".
        let text = "Reproduced.\n\n```pastey-message to=codex\nsubject: My sources\n\nThe gadget:\n\n```python\nclass Gen2(Gen):\n    pass\n```\n\n`stage2.py` is the same schedule.\n```\n\n```pastey-summary\ndone: sent sources\n```\n";
        let blocks = extract(text);
        assert!(blocks.problems.is_empty(), "{:?}", blocks.problems);
        assert_eq!(blocks.messages.len(), 1);
        assert!(blocks.messages[0].body.contains("```python\nclass Gen2(Gen):"));
        assert!(blocks.messages[0].body.ends_with("`stage2.py` is the same schedule."));
        assert_eq!(blocks.summary.unwrap().done.as_deref(), Some("sent sources"));
    }

    #[test]
    fn a_longer_fence_closes_only_on_as_many_backticks() {
        let text = "````pastey-message to=web\nsubject: Snippet\n\n```\nplain fence\n```\n````\n";
        let blocks = extract(text);
        assert!(blocks.problems.is_empty(), "{:?}", blocks.problems);
        assert_eq!(blocks.messages[0].body, "```\nplain fence\n```");
        // Three backticks never open a block that only four may close.
        assert!(extract("````pastey-message to=web\nsubject: x\n\nbody\n```\n").messages.is_empty());
    }
}
