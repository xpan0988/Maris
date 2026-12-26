//! Notifications: the user need not keep Maris in front to learn that a run
//! they started ended, failed, or needs them.
//!
//! A notification carries no authority: it says that something needs the
//! user, and where. Approvals and answers still happen in Pastey, through
//! the existing authenticated paths, bound to the exact request. Channels:
//! - a local OS notification on this device (macOS `osascript`, Linux
//!   `notify-send`; nothing on Windows yet);
//! - a program the user chose, run with one JSON argument, through which the
//!   user's own tools may email, text or push (no Pastey cloud). It gets only
//!   "something needs you" unless the user allowed details.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct NotificationSettingsV1 {
    /// A notification on this device for each run event.
    #[serde(default = "yes")]
    pub(crate) local: bool,
    /// A program the user chose, and its fixed arguments; Pastey adds one
    /// JSON argument last. Empty: none.
    #[serde(default)]
    pub(crate) command: Vec<String>,
    /// Whether the program receives what happened (Agent, folder, text),
    /// or only that something needs the user. Local notifications always
    /// show it: they stay on this device.
    #[serde(default)]
    pub(crate) include_details: bool,
}

fn yes() -> bool {
    true
}

impl Default for NotificationSettingsV1 {
    fn default() -> Self {
        Self {
            local: true,
            command: Vec::new(),
            include_details: false,
        }
    }
}

impl NotificationSettingsV1 {
    pub(crate) fn validate(&self) -> AppResult<()> {
        if self.command.len() > 16
            || self.command.iter().any(|part| {
                part.is_empty() || part.len() > 1024 || part.chars().any(char::is_control)
            })
        {
            return Err(AppError::InvalidInput(
                "The notification program is not one program with a few plain arguments.".into(),
            ));
        }
        if let Some(program) = self.command.first() {
            if !std::path::Path::new(program).is_absolute() {
                return Err(AppError::InvalidInput(
                    "Name the notification program by its full path.".into(),
                ));
            }
        }
        Ok(())
    }
}

/// One run event the user hears about.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NeedsYouV1 {
    /// The folder's name.
    pub(crate) place: String,
    /// `finished`, `failed`, `unknown`, `leftover`, `approval`, `test`.
    pub(crate) kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) agent: Option<String>,
    /// Short, shown locally; sent to the program only with details allowed.
    pub(crate) text: String,
    /// Where a Companion opens it: `maris://host/<HostRef>/item/<id>`, the
    /// item of the attention list. Identifiers only, so the program gets it
    /// with or without details.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) link: Option<String>,
}

/// The link a Companion opens at an attention item of this Host; it names
/// the item by its collapse id, never by an internal id.
pub(crate) fn item_link(host_ref: &str, item_id: &str) -> String {
    maris_companion::push::item_link(host_ref, item_id)
}

fn title(item: &NeedsYouV1) -> String {
    let agent = item.agent.as_deref().unwrap_or("An Agent");
    match item.kind {
        "approval" => format!("{agent} waits for your approval"),
        "waiting" => format!("{agent} is waiting in its own client"),
        "finished" => format!("{agent} finished"),
        "failed" => format!("{agent} failed"),
        "unknown" => format!("{agent}: outcome unknown"),
        "leftover" => format!("{agent} left commands running"),
        _ => "Maris".to_owned(),
    }
}

/// The JSON argument the user's program receives.
pub(crate) fn payload(items: &[NeedsYouV1], details: bool) -> String {
    let shown: Vec<serde_json::Value> = items
        .iter()
        .map(|item| {
            if details {
                serde_json::to_value(item).unwrap_or_default()
            } else {
                match &item.link {
                    Some(link) => serde_json::json!({ "kind": item.kind, "link": link }),
                    None => serde_json::json!({ "kind": item.kind }),
                }
            }
        })
        .collect();
    serde_json::json!({
        "type": "pastey-needs-you",
        "count": items.len(),
        "items": shown,
        "note": "Open Maris to answer. This message grants nothing.",
    })
    .to_string()
}

/// Sends `items` through the enabled channels. Blocking (bounded); call it
/// off every lock.
pub(crate) fn send(settings: &NotificationSettingsV1, items: &[NeedsYouV1]) -> Vec<String> {
    let mut problems = Vec::new();
    if items.is_empty() {
        return problems;
    }
    if settings.local {
        for item in items.iter().take(3) {
            let heading = format!("Maris · {}", item.place);
            let body = format!("{}: {}", title(item), item.text);
            if !local(&heading, &body) {
                problems.push("a local notification could not be shown".into());
                break;
            }
        }
    }
    if let Some((program, arguments)) = settings.command.split_first() {
        let mut args: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let json = payload(items, settings.include_details);
        args.push(&json);
        match crate::native_agent::run_bounded(
            std::path::Path::new(program),
            &args,
            std::time::Duration::from_secs(15),
        ) {
            Some((true, _)) => {}
            Some((false, _)) => problems.push("the notification program failed".into()),
            None => problems.push("the notification program did not run, or ran too long".into()),
        }
    }
    problems
}

/// A local notification: the text is passed as arguments, never as script.
fn local(heading: &str, body: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        let found = crate::native_agent::run_bounded(
            std::path::Path::new("/usr/bin/osascript"),
            &[
                "-e",
                "on run argv",
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
                "-e",
                "end run",
                heading,
                body,
            ],
            std::time::Duration::from_secs(5),
        );
        return matches!(found, Some((true, _)));
    }
    #[cfg(target_os = "linux")]
    {
        let found = crate::native_agent::run_bounded(
            std::path::Path::new("notify-send"),
            &[heading, body],
            std::time::Duration::from_secs(5),
        );
        return matches!(found, Some((true, _)));
    }
    #[allow(unreachable_code)]
    {
        let _ = (heading, body);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_gets_only_that_something_needs_you_unless_details_are_allowed() {
        let items = vec![NeedsYouV1 {
            place: "mobile".into(),
            kind: "failed",
            agent: Some("Claude Code".into()),
            text: "The turn failed.".into(),
            link: Some(item_link("host:mac", "failed:native-agent:1")),
        }];
        let bare = payload(&items, false);
        assert!(bare.contains("\"count\":1"));
        assert!(bare.contains("\"kind\":\"failed\""));
        assert!(
            !bare.contains("The turn failed")
                && !bare.contains("mobile")
                && !bare.contains("Claude")
        );
        assert!(bare.contains("grants nothing"));
        assert!(
            bare.contains("\"link\":\"maris://host/host:mac/item/"),
            "where to open it, with or without details"
        );
        assert!(!bare.contains("native-agent:1"));
        let detailed = payload(&items, true);
        assert!(
            detailed.contains("The turn failed.") && detailed.contains("\"agent\":\"Claude Code\"")
        );
        assert!(
            !detailed.contains("native-agent:1"),
            "internal ids stay local"
        );
        assert!(NotificationSettingsV1 {
            command: vec!["notify.sh".into()],
            ..Default::default()
        }
        .validate()
        .is_err());
        let program = std::env::current_exe().unwrap().display().to_string();
        assert!(NotificationSettingsV1 {
            command: vec![program.clone(), "a\nb".into()],
            ..Default::default()
        }
        .validate()
        .is_err());
        NotificationSettingsV1 {
            command: vec![program, "--to".into(), "me".into()],
            ..Default::default()
        }
        .validate()
        .unwrap();
    }
}
