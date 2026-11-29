//! Maris's collaboration tools: the MCP binding of a member's acts
//! (`docs/research/agent-collaboration-links.md`, "MCP binding").
//!
//! Maris's own executable, started by a member's harness with
//! `TOOLS_SERVER_ARG <view>`, serves five tools over stdio MCP:
//!
//! - `message`, `summary`, `wait` and `plan` publish the same acts as the
//!   fenced blocks, checked by the same code (`published::act_from_call`,
//!   and `plan::parse` for a plan's lines). A refused call is answered at
//!   once as a tool error, so the Agent can correct it within its turn. A
//!   call that passes is still only an act of the turn: Maris takes it from
//!   the harness's report of the call when the turn ends, under the same
//!   rules as blocks. Nothing is delivered or written here.
//! - `read` answers with the member's view, as Maris wrote it before the
//!   turn: a read the Agent starts. Nothing is ever pushed into a turn.
//!
//! The server holds no authority: it decides nothing about members,
//! approvals, grants or hops, and writes nothing. Identity is the turn
//! Maris runs, whose harness reports each call.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::plan;
use crate::native_agent::published::{
    act_from_call, ActV1, CollaborationToolsV1, ACT_TOOLS, MAX_MESSAGE_BODY_BYTES, MAX_PLAN_BYTES,
    MAX_PUBLISHED_MESSAGES, MAX_SUMMARY_BYTES, READ_TOOL, TOOLS_SERVER, TOOLS_SERVER_ARG,
};

/// The most of a view `read` answers with.
pub(crate) const MAX_VIEW_BYTES: usize = 48 * 1024;
/// One JSON-RPC line the server reads; a longer one is answered as invalid.
const MAX_REQUEST_BYTES: usize = 256 * 1024;

/// In the server process: serves the tools when started as their server.
pub(crate) fn run_if_requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(TOOLS_SERVER_ARG)) {
        return false;
    }
    let Some(view) = args.next().map(PathBuf::from) else {
        eprintln!("maris: {TOOLS_SERVER_ARG} needs the path of the member's view");
        std::process::exit(2);
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(stdin.lock(), stdout.lock(), &view);
    true
}

/// Every tool is annotated read-only, because none changes anything: an
/// act tool only checks its call and answers, and Maris takes the act at
/// the turn's end from the harness's report, as it takes a block from the
/// reply. The annotation lets Claude Code's `plan` mode (Maris's read-only
/// planning turn) run them: without it, `-p` denied the call there even
/// with `--allowedTools` (plan-mode probe, 2026-11-29), while the same act
/// as a block was allowed. It allows nothing in the member's folder.
fn tool(name: &str, description: &str, properties: Value, required: &[&str], idempotent: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": idempotent, "openWorldHint": false},
    })
}

/// The tools, as `tools/list` answers.
pub(crate) fn definitions() -> Value {
    let text = |description: &str| json!({"type": "string", "description": description});
    json!([
        tool(
            "message",
            &format!("Send a message to another member of your collaboration, or to `user`. It is checked now; Maris publishes it when your turn ends (at most {MAX_PUBLISHED_MESSAGES} per turn). Send one only when the recipient must know or do something; never to acknowledge."),
            json!({
                "to": text("The member's alias, or `user`."),
                "subject": text("One line."),
                "body": text(&format!("At most {} KiB; split longer content over several messages.", MAX_MESSAGE_BODY_BYTES / 1024)),
            }),
            &["to", "subject", "body"],
            false,
        ),
        tool(
            "summary",
            &format!("Record where your work stands, when this turn finished a stage, made a decision or got blocked. At most one per turn, {} KiB in all.", MAX_SUMMARY_BYTES / 1024),
            json!({"done": text("What is done."), "decisions": text("What you decided."), "open": text("What is open."), "next": text("What comes next.")}),
            &[],
            false,
        ),
        tool(
            "wait",
            "Declare that you cannot go on until a member or `user` answers or delivers something; end your turn after it. At most one per turn.",
            json!({"on": text("The member's alias, or `user`."), "for": text("What you need, in one line."), "until": text("How long to wait, such as 30m, 2h or 1d (default 2h).")}),
            &["on", "for"],
            false,
        ),
        tool(
            "plan",
            &format!("Propose the collaboration's plan (`plan`: its lines, as the note describes) or accept a revision as it stands (`accept`: such as r2@<digest>, the digest Maris shows for it); one of the two. At most one per turn, {} KiB.", MAX_PLAN_BYTES / 1024),
            json!({"plan": text("The plan's lines: understanding, task, integration (proposal), or done/blocked lines (progress)."), "accept": text("The revision you accept, with the digest Maris shows for it, such as r2@3f9c0a1b2c4d.")}),
            &[],
            false,
        ),
        tool(
            "attest",
            "Ask Maris to attest that a value you publish appeared in the output of a command you ran in this turn (only where your user turned attestation on). Maris checks the last run of that command against what your harness reported, when your turn ends. It attests output membership, never that the value is right, and delivers nothing by itself.",
            json!({
                "value": text("The value, one line, as it appears in the output (a whole word or line)."),
                "command": text("The command exactly as you ran it."),
            }),
            &["value", "command"],
            false,
        ),
        tool(
            READ_TOOL,
            "Read your view of the collaboration as Maris wrote it before this turn: its members, the shared plan, summaries, and the messages to and from you.",
            json!({}),
            &[],
            true,
        ),
    ])
}

/// The answer to one call: its text, and whether it was refused.
fn call(tool: &str, arguments: &Value, view: &Path) -> (String, bool) {
    if tool == READ_TOOL {
        return match std::fs::read(view) {
            Ok(bytes) => {
                let mut text = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_VIEW_BYTES)]).into_owned();
                if bytes.len() > MAX_VIEW_BYTES {
                    text.push_str("\n…");
                }
                (text, false)
            }
            Err(_) => ("Maris wrote no view for this turn.".into(), true),
        };
    }
    if !ACT_TOOLS.contains(&tool) {
        return (format!("Maris has no collaboration tool `{tool}`."), true);
    }
    let checked = act_from_call(tool, arguments).and_then(|act| match &act {
        ActV1::Plan(raw) => plan::parse(&raw.info, &raw.body).map(|_| act.clone()),
        _ => Ok(act),
    });
    match checked {
        // An attestation needs the turn's command output, which this
        // server never sees: it is checked when the turn ends.
        Ok(ActV1::Attest(_)) => (
            "Requested. Maris checks it against this turn's command output when your turn ends, and tells you if it does not match.".into(),
            false,
        ),
        Ok(_) => (
            format!(
                "Taken for this turn, within its limits ({MAX_PUBLISHED_MESSAGES} messages, 1 summary, 1 wait, 1 plan): Maris publishes it when your turn ends, under the collaboration's rules, as it would a block. One over a limit is not taken, and you are told."
            ),
            false,
        ),
        Err(problem) => (format!("Not taken: {problem}. Correct it and call again."), true),
    }
}

fn reply(output: &mut impl Write, id: &Value, result: Result<Value, (i64, String)>) {
    let message = match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, text)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}}),
    };
    let _ = writeln!(output, "{message}");
    let _ = output.flush();
}

/// Serves JSON-RPC lines from `input` until it ends.
pub(crate) fn serve(input: impl BufRead, mut output: impl Write, view: &Path) {
    for line in input.split(b'\n') {
        let Ok(line) = line else { break };
        if line.len() > MAX_REQUEST_BYTES {
            reply(&mut output, &Value::Null, Err((-32600, "request too large".into())));
            continue;
        }
        let Ok(request) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        // A notification (no id) needs no answer.
        let Some(id) = request.get("id").filter(|id| !id.is_null()).cloned() else {
            continue;
        };
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let result = match request.get("method").and_then(Value::as_str) {
            Some("initialize") => Ok(json!({
                "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": TOOLS_SERVER, "version": env!("CARGO_PKG_VERSION")},
            })),
            Some("tools/list") => Ok(json!({"tools": definitions()})),
            Some("tools/call") => {
                let tool = params.get("name").and_then(Value::as_str).unwrap_or("");
                let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let (text, refused) = call(tool, &arguments, view);
                Ok(json!({"content": [{"type": "text", "text": text}], "isError": refused}))
            }
            Some("ping") => Ok(json!({})),
            Some(method) => Err((-32601, format!("unknown method {method}"))),
            None => Err((-32600, "no method".into())),
        };
        reply(&mut output, &id, result);
    }
}

/// Where a member's tools live under Maris's data: its view and Claude
/// Code's server file. Private to this device's user.
pub(crate) fn binding_for(program: PathBuf, root: &Path, collaboration_id: &str, alias: &str) -> CollaborationToolsV1 {
    // A collaboration id is `collaboration:<uuid>`: a folder name of its own.
    let folder = root.join(&blake3::hash(collaboration_id.as_bytes()).to_hex()[..16]);
    CollaborationToolsV1 {
        program,
        view: folder.join(format!("{alias}.view.md")),
        claude_config: folder.join(format!("{alias}.mcp.json")),
    }
}

/// Writes `view` and Claude Code's server file for `tools` (owner-only).
pub(crate) fn write_binding(tools: &CollaborationToolsV1, view: &str) -> std::io::Result<()> {
    if let Some(folder) = tools.view.parent() {
        std::fs::create_dir_all(folder)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let bounded = &view.as_bytes()[..view.len().min(MAX_VIEW_BYTES)];
    write_private(&tools.view, bounded)?;
    write_private(&tools.claude_config, tools.claude_config_json().as_bytes())
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(lines: &[Value], view: &Path) -> Vec<Value> {
        let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let mut output = Vec::new();
        serve(input.as_bytes(), &mut output, view);
        String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    fn call_line(id: u64, tool: &str, arguments: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": tool, "arguments": arguments}})
    }

    #[test]
    fn the_server_lists_its_tools_and_checks_each_act_as_the_blocks_are_checked() {
        let folder = std::env::temp_dir().join(format!("maris-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let view = folder.join("web.view.md");
        std::fs::write(&view, "# Your view\nMembers: api, web").unwrap();
        let answers = session(
            &[
                json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
                call_line(3, "message", json!({"to": "api", "subject": "Ready", "body": "Split done."})),
                // The same rules as a block: no body.
                call_line(4, "message", json!({"to": "api", "subject": "Ready", "body": " "})),
                call_line(5, "message", json!({"to": "api", "subject": "Ready", "body": "x".repeat(MAX_MESSAGE_BODY_BYTES + 1)})),
                call_line(6, "wait", json!({"on": "api", "for": "the split", "until": "soon"})),
                call_line(7, "plan", json!({"accept": "r2"})),
                call_line(8, "plan", json!({"plan": "understanding: x\ntask a: b | colour=blue"})),
                call_line(9, "summary", json!({})),
                call_line(10, "read", json!({})),
                call_line(11, "push", json!({})),
                json!({"jsonrpc": "2.0", "id": 12, "method": "resources/list"}),
            ],
            &view,
        );
        assert_eq!(answers.len(), 12, "the notification is not answered");
        assert_eq!(answers[0]["result"]["serverInfo"]["name"], "maris");
        let tools = answers[1]["result"]["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["message", "summary", "wait", "plan", "attest", "read"]);
        // Read-only, as they are: so Claude Code's plan mode runs them.
        assert!(tools.iter().all(|tool| tool["annotations"]["readOnlyHint"] == true && tool["annotations"]["destructiveHint"] == false));
        assert_eq!(tools[0]["annotations"]["idempotentHint"], false, "two calls send two messages");
        assert_eq!(tools[5]["annotations"]["idempotentHint"], true);
        let refused = |index: usize| answers[index]["result"]["isError"].as_bool().unwrap();
        let text = |index: usize| answers[index]["result"]["content"][0]["text"].as_str().unwrap().to_owned();
        assert!(!refused(2) && text(2).starts_with("Taken for this turn, within its limits"));
        assert!(refused(3) && text(3).contains("no body") && text(3).contains("Correct it and call again"));
        assert!(refused(4) && text(4).contains("over 4096"));
        assert!(refused(5) && text(5).contains("duration"));
        assert!(!refused(6), "{}", text(6));
        assert!(refused(7) && text(7).contains("unknown field `colour`"), "a plan's lines are parsed as a block's are: {}", text(7));
        assert!(refused(8) && text(8).contains("none of done"));
        assert!(!refused(9) && text(9).contains("Members: api, web"));
        assert!(refused(10) && text(10).contains("no collaboration tool `push`"));
        assert_eq!(answers[11]["error"]["code"], -32601);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn binding_files_are_private_and_name_the_server() {
        let folder = std::env::temp_dir().join(format!("maris-binding-{}", uuid::Uuid::new_v4()));
        let tools = binding_for(PathBuf::from("/opt/Maris"), &folder, "collaboration:1234", "web");
        write_binding(&tools, "view").unwrap();
        assert_eq!(std::fs::read_to_string(&tools.view).unwrap(), "view");
        let config: Value = serde_json::from_str(&std::fs::read_to_string(&tools.claude_config).unwrap()).unwrap();
        assert_eq!(config["mcpServers"]["maris"]["args"], json!([TOOLS_SERVER_ARG, tools.view.to_string_lossy()]));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&tools.view).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(tools.view.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        }
        assert_eq!(
            CollaborationToolsV1::claude_allowed_tools(),
            "mcp__maris__message,mcp__maris__summary,mcp__maris__wait,mcp__maris__plan,mcp__maris__attest,mcp__maris__read"
        );
        let overrides = tools.codex_overrides();
        assert_eq!(overrides[0], "mcp_servers.maris.command=\"/opt/Maris\"");
        assert!(overrides[1].contains(TOOLS_SERVER_ARG));
        assert_eq!(overrides[2], "mcp_servers.maris.default_tools_approval_mode=\"approve\"");
        let _ = std::fs::remove_dir_all(folder);
    }
}
