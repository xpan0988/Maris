//! One ACP connection, one prompt. No automatic retry after submission.
use super::*;
use activity::NativeActivityV1 as Activity;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, Stdio},
    sync::mpsc,
};
use NativeTurnOutcomeV1 as Outcome;

struct Client<'a> {
    child: Child,
    stdin: Option<ChildStdin>,
    frames: mpsc::Receiver<Value>,
    run: &'a Run,
    progress: &'a dyn NativeInvocationProgressV1,
    observed: Option<Value>,
    session: Option<String>,
    submitted: bool,
    cancelled: Option<Instant>,
    denied: bool,
    started: bool,
    end: Option<String>,
    quota: Option<crate::native_agent::quota::Quota>,
    text: String,
    _overlay: runtime::Overlay,
}

impl Drop for Client<'_> {
    fn drop(&mut self) {
        self.stdin.take();
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn outcome(kind: Outcome, summary: &str) -> NativeInvocationOutcomeV1 {
    NativeInvocationOutcomeV1 {
        kind,
        summary: Some(summary.into()),
        output: None,
    }
}

pub(super) fn execute(
    run: &Run,
    progress: &dyn NativeInvocationProgressV1,
) -> NativeInvocationOutcomeV1 {
    let mut client = match Client::open(run, progress) {
        Ok(client) => client,
        Err(_) => {
            return outcome(
                Outcome::NotStarted,
                "Cannot launch DSH. Check the supported version and ACP profile.",
            )
        }
    };
    match client.drive() {
        Ok(result) => result,
        Err(_) if client.submitted => outcome(
            Outcome::Unknown,
            "DSH disconnected. Check the original session before continuing.",
        ),
        Err(_) if run.stop.load(Ordering::Acquire) => {
            outcome(Outcome::Cancelled, "Stopped before the DSH prompt.")
        }
        Err(e) => outcome(Outcome::NotStarted, &e.message()),
    }
}

impl<'a> Client<'a> {
    fn open(run: &'a Run, progress: &'a dyn NativeInvocationProgressV1) -> AppResult<Self> {
        let overlay = runtime::Overlay::new(json!({"live":true}))?;
        let mut command = overlay.command(&runtime::program()?);
        if let Some(tools) = &run.tools {
            command.envs(tools.env());
        }
        let mut child = command
            .current_dir(&run.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let (tx, frames) = mpsc::sync_channel(16);
        std::thread::spawn(move || loop {
            let mut line = Vec::new();
            if output
                .by_ref()
                .take(4 * 1024 * 1024)
                .read_until(b'\n', &mut line)
                .is_err()
                || line.last() != Some(&b'\n')
            {
                break;
            }
            let Ok(frame) = serde_json::from_slice::<Value>(&line) else {
                break;
            };
            if tx.send(frame).is_err() {
                break;
            }
        });
        Ok(Self {
            child,
            stdin,
            frames,
            run,
            progress,
            observed: None,
            session: None,
            submitted: false,
            cancelled: None,
            denied: false,
            started: false,
            end: None,
            quota: None,
            text: String::new(),
            _overlay: overlay,
        })
    }
    fn write(&mut self, frame: Value) -> AppResult<()> {
        let input = self.stdin.as_mut().unwrap();
        writeln!(input, "{frame}")?;
        input.flush()?;
        Ok(())
    }
    fn request(&mut self, id: u64, method: &str, params: Value) -> AppResult<Value> {
        let since = Instant::now();
        let prompt = method == "session/prompt";
        if self.run.stop.load(Ordering::Acquire) && method != "session/close" {
            return Err(invalid("Stopped."));
        }
        if prompt {
            self.submitted = true;
        }
        self.write(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        loop {
            if !prompt && since.elapsed() > Duration::from_secs(30) {
                return Err(invalid("DSH did not answer the ACP request."));
            }
            if self.run.stop.load(Ordering::Acquire) && self.cancelled.is_none() {
                if !self.submitted {
                    return Err(invalid("Stopped."));
                }
                if prompt {
                    self.write(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":self.session}}))?;
                    self.cancelled = Some(Instant::now());
                }
            }
            if self
                .cancelled
                .is_some_and(|t| t.elapsed() > Duration::from_secs(10))
            {
                return Err(invalid("DSH Stop unconfirmed."));
            }
            let msg = match self.frames.recv_timeout(Duration::from_millis(100)) {
                Ok(msg) => msg,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return Err(invalid("DSH disconnected. Check the ACP profile.")),
            };
            if msg["jsonrpc"] != "2.0" {
                return Err(invalid("Incompatible DSH ACP response."));
            }
            let p = &msg["params"];
            match msg["method"].as_str() {
                Some("maris/observed") => {
                    if p["marker"].is_string() {
                        self.observed = Some(p.clone())
                    } else if prompt && p["id"].as_str() == self.session.as_deref() {
                        if p["start"] == true {
                            self.started = true;
                            self.end = None;
                            self.quota = None;
                            self.text.clear()
                        }
                        if self.started && p["end"].is_string() {
                            self.quota = crate::native_agent::quota::error(&p["quota"]);
                            self.end = p["end"].as_str().map(str::to_owned)
                        }
                    }
                }
                Some("session/update")
                    if prompt && p["sessionId"].as_str() == self.session.as_deref() =>
                {
                    self.update(&p["update"])
                }
                Some("session/request_permission") => {
                    // ACP supplies a call id without the reviewable command.
                    // No implicit allow, even on an accepted Bridge.
                    self.denied = true;
                    self.progress.activity(Activity::Denied {
                        label: "DSH approval unavailable in Maris".into(),
                    });
                    self.write(json!({"jsonrpc":"2.0","id":msg["id"],"result":{"outcome":{"outcome":"cancelled"}}}))?;
                }
                None if msg["id"] == id => {
                    if msg.get("error").is_some() || !msg["result"].is_object() {
                        return Err(invalid(match method {
                            "session/resume" => "DSH refused this session. Check its workspace, writer lock, version and attached Sources.",
                            "session/set_config_option" => "DSH rejected the selected model or effort. Refresh its model list.",
                            _ => "DSH refused the ACP request. Check its profile, sign-in and attached Sources.",
                        }));
                    }
                    return Ok(msg["result"].clone());
                }
                Some(_) if msg.get("id").is_some() => {
                    return Err(invalid("Unsupported DSH client request."))
                }
                _ => {}
            }
        }
    }
    fn update(&mut self, u: &Value) {
        let id = u["toolCallId"].as_str().unwrap_or_default().to_owned();
        match u["sessionUpdate"].as_str() {
            Some("agent_message_chunk")
                if u["content"]["type"] == "text"
                    && self.text.len() < MAX_CAPABILITY_PAYLOAD_BYTES =>
            {
                if let Some(text) = u["content"]["text"].as_str() {
                    self.text.push_str(text)
                }
            }
            Some("tool_call") => self.progress.activity(Activity::Started {
                id,
                label: u["title"].as_str().unwrap_or("DSH tool").into(),
                command: u["kind"] == "execute",
            }),
            Some("tool_call_update")
                if matches!(u["status"].as_str(), Some("completed" | "failed")) =>
            {
                self.progress.activity(Activity::Finished {
                    id,
                    failed: u["status"] == "failed",
                })
            }
            _ => {}
        }
    }
    fn drive(&mut self) -> AppResult<NativeInvocationOutcomeV1> {
        let init = self.request(
            1,
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{}}),
        )?;
        let caps = &init["agentCapabilities"]["sessionCapabilities"];
        if init["protocolVersion"] != 1
            || init["agentInfo"]["name"] != "deepseek-harness-acp"
            || ["resume", "close", "list"]
                .iter()
                .any(|k| !caps[*k].is_object())
        {
            return Err(invalid("Incompatible DSH ACP interface."));
        }
        let parsed = &self.run.parsed;
        let servers: Vec<_> = self
            .run
            .tools
            .iter()
            .map(|tools| {
                json!({
                    "name": "maris", "command": dunce::simplified(&tools.program),
                    "args": tools.server_args(), "env": []
                })
            })
            .collect();
        let mut params = json!({"cwd":dunce::simplified(&self.run.folder),"mcpServers":servers});
        let mut config = if let Some(id) = &parsed.session_id {
            params["sessionId"] = json!(id);
            self.request(2, "session/resume", params)?
        } else {
            self.request(2, "session/new", params)?
        };
        let id = parsed
            .session_id
            .as_deref()
            .or_else(|| config["sessionId"].as_str())
            .and_then(|id| NativeSessionRefV1::named("dsh", id))
            .ok_or_else(|| invalid("DSH did not return a session id."))?
            .session_id;
        // The plugin observes the actual Session under DSH's writer lease.
        let seen = self
            .observed
            .as_ref()
            .ok_or_else(|| invalid("DSH Session observation unavailable."))?;
        if seen["id"] != id
            || seen["cwd"]
                .as_str()
                .and_then(|p| Path::new(p).canonicalize().ok())
                .as_ref()
                != Some(&self.run.folder)
            || parsed.marker.as_ref().is_some_and(|m| seen["marker"] != *m)
        {
            return Err(invalid(
                "DSH session or history changed. Inspect it again. No prompt was sent.",
            ));
        }
        // A new ACP prompt can wake an older, queued DSH message first.
        // Leave the queue untouched for the user to inspect in DSH.
        if seen["pending"] != false {
            return Err(invalid("DSH could not confirm an empty session inbox. Review pending input in DSH before continuing."));
        }
        self.session = Some(id.clone());
        self.progress.conversation_established(
            if parsed.session_id.is_some() {
                NativeConversationContinuityV1::Continued
            } else {
                NativeConversationContinuityV1::New
            },
            OpaqueCapabilityPayloadV1::new(json!({"sessionId":id})),
        );
        for (n, key, choice) in [
            (3, "model", &parsed.options.model),
            (4, "reasoning_effort", &parsed.options.effort),
        ] {
            let Some(choice) = choice else { continue };
            let value = option(&config, key, choice).ok_or_else(|| {
                invalid("DSH does not offer this model or effort for this session.")
            })?;
            config = self.request(
                n,
                "session/set_config_option",
                json!({"sessionId":id,"configId":key,"value":value}),
            )?;
            if !config["configOptions"].as_array().is_some_and(|rows| {
                rows.iter()
                    .any(|row| row["id"] == key && row["currentValue"] == value)
            }) {
                return Err(invalid("DSH did not confirm the selected option."));
            }
        }
        let result = self.request(
            5,
            "session/prompt",
            json!({"sessionId":id,"prompt":[{"type":"text","text":parsed.task}]}),
        )?;
        self.request(6, "session/close", json!({"sessionId":id}))?;
        Ok(match (result["stopReason"].as_str(), self.end.as_deref()) {
            _ if self.denied => outcome(
                Outcome::FailedWithPublicSummary,
                "DSH requested an approval unavailable in Maris. Review it in DSH.",
            ),
            (Some("cancelled"), _) => outcome(Outcome::Cancelled, "DSH stopped."),
            _ if self.quota.is_some() => outcome(Outcome::QuotaExhausted(self.quota.and_then(|q| q.0)), "DeepSeek quota exhausted."),
            (Some("end_turn"), Some("completed")) => NativeInvocationOutcomeV1 {
                kind: Outcome::Completed,
                summary: None,
                output: OpaqueCapabilityPayloadV1::text_output(&self.text),
            },
            (_, Some("interrupted" | "aborted")) => outcome(Outcome::Interrupted, "DSH was interrupted."),
            (_, None) => outcome(Outcome::Unknown, "DSH did not confirm the turn outcome."),
            _ => outcome(
                Outcome::FailedWithPublicSummary,
                "DSH did not complete the turn. Check authentication, model and permissions in DSH.",
            ),
        })
    }
}

// Send back only an opaque value the actual session offered.
fn option(config: &Value, key: &str, choice: &str) -> Option<String> {
    let options = config["configOptions"]
        .as_array()?
        .iter()
        .find(|o| o["id"] == key)?["options"]
        .as_array()?;
    for group in options {
        for item in group["options"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(group))
        {
            let value = item["value"].as_str()?;
            if key == "model" {
                let [provider, model]: [String; 2] = serde_json::from_str(value).ok()?;
                if matches!(provider.as_str(), "deepseek-official" | "deepseek-account")
                    && format!("{provider}/{model}") == choice
                {
                    return Some(value.into());
                }
            } else if value == choice {
                return Some(value.into());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_must_be_offered_by_this_session_and_provider() {
        let value = json!(["deepseek-account", "model-from-the-session"]).to_string();
        let config = json!({"configOptions":[
            {"id":"model","options":[{"options":[{"value":value}]}]},
            {"id":"reasoning_effort","options":[{"value":"effort-from-the-session"}]}
        ]});
        assert_eq!(
            option(&config, "model", "deepseek-account/model-from-the-session"),
            Some(value)
        );
        assert!(option(&config, "model", "deepseek-official/model-from-the-session").is_none());
        assert!(option(&config, "reasoning_effort", "unlisted").is_none());
        assert_eq!(
            option(&config, "reasoning_effort", "effort-from-the-session").as_deref(),
            Some("effort-from-the-session")
        );
    }
}
