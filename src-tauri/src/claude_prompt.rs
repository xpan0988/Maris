//! A per-turn PermissionRequest hook. No answer means native policy applies.
use crate::native_agent::{
    native_decision_content_digest, NativeDecisionContentV1, NativeDecisionKindV1,
    NativeDecisionReviewV1, NativeDecisionStateV1, NativeDecisionV1,
};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::Shutdown,
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::Duration,
};

const ARG: &str = "--maris-claude-permission";
const MAX: u64 = 32768;

pub fn helper() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(ARG)) {
        return false;
    }
    if let (Some(path), Some(owner)) = (args.next(), args.next()) {
        let _ = relay(
            Path::new(&path),
            owner.to_str().and_then(|s| s.parse().ok()),
        );
    }
    true
}

fn relay(path: &Path, owner: Option<libc::pid_t>) -> std::io::Result<()> {
    let mut data = Vec::new();
    std::io::stdin().take(MAX + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX {
        return Ok(());
    }
    let mut stream = UnixStream::connect(path)?;
    use std::os::fd::AsRawFd;
    let mut peer: libc::pid_t = 0;
    let mut len = std::mem::size_of_val(&peer) as libc::socklen_t;
    // Both output pointers are valid for the duration of getsockopt.
    let ok = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&mut peer as *mut libc::pid_t).cast(),
            &mut len,
        )
    };
    if ok != 0 || peer <= 0 || Some(peer) != owner {
        return Ok(());
    }
    stream.set_read_timeout(Some(Duration::from_secs(125)))?;
    stream.write_all(&data)?;
    stream.shutdown(Shutdown::Write)?;
    let mut answer = [0];
    stream.read_exact(&mut answer)?;
    let behavior = match answer[0] {
        1 => "allow",
        2 => "deny",
        _ => return Ok(()),
    };
    println!(
        "{}",
        json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":behavior}}})
    );
    Ok(())
}

pub struct Listener {
    path: PathBuf,
    listener: UnixListener,
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}
pub struct Pending {
    pub review: NativeDecisionReviewV1,
    stream: UnixStream,
}
impl Pending {
    pub fn answer(&mut self, id: &str, digest: &str, decision: NativeDecisionV1, now: i64) -> bool {
        if self.review.review_ref != id
            || self.review.content_digest != digest
            || self.review.expires_at <= now
            || self.review.state != NativeDecisionStateV1::Pending
        {
            return false;
        }
        let byte = match decision {
            NativeDecisionV1::Accept => 1,
            NativeDecisionV1::Decline => 2,
        };
        if self.stream.write_all(&[byte]).is_err() {
            return false;
        }
        self.review.state = NativeDecisionStateV1::Submitted;
        true
    }
}
impl Listener {
    pub fn new() -> std::io::Result<Self> {
        let dir = Path::new("/private/tmp").join(format!("maris-{}", uuid::Uuid::new_v4()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let path = dir.join("prompt");
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        Ok(Self { path, listener })
    }
    pub fn settings(&self, exe: &Path) -> Option<Value> {
        let program = exe.to_str()?.replace('\'', "'\\''");
        let command = format!(
            "'{program}' {ARG} '{}' {}",
            self.path.display(),
            std::process::id()
        );
        Some(
            json!({"PermissionRequest":[{"matcher":"^Bash$","hooks":[{"type":"command","command":command,"timeout":130}]}]}),
        )
    }
    pub fn receive(&self, session: &str, workspace: &Path) -> Option<Pending> {
        let (mut stream, _) = self.listener.accept().ok()?;
        stream
            .set_read_timeout(Some(Duration::from_millis(300)))
            .ok()?;
        let mut bytes = Vec::new();
        (&mut stream).take(MAX + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX {
            return None;
        }
        let request: Value = serde_json::from_slice(&bytes).ok()?;
        let review = review(&request, session, workspace)?;
        Some(Pending { review, stream })
    }
}

fn review(event: &Value, session: &str, workspace: &Path) -> Option<NativeDecisionReviewV1> {
    if event["hook_event_name"] != "PermissionRequest"
        || event["session_id"] != session
        || event["tool_name"] != "Bash"
        || event["cwd"].as_str()? != workspace.to_str()?
    {
        return None;
    }
    let input = event["tool_input"].as_object()?;
    if input
        .keys()
        .any(|key| !matches!(key.as_str(), "command" | "description"))
    {
        return None;
    }
    let command = input.get("command")?.as_str()?;
    if command.trim().is_empty()
        || command.len() > 4096
        || command
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return None;
    }
    let content = NativeDecisionContentV1 {
        command: Some(command.into()),
        cwd: Some(workspace.to_str()?.into()),
        reason: Some("Claude Code · Bash · this command only".into()),
        ..Default::default()
    };
    let kind = NativeDecisionKindV1::CommandExecution;
    let now = crate::storage::now_ts();
    Some(NativeDecisionReviewV1 {
        review_ref: format!("native-decision:claude:{}", uuid::Uuid::new_v4()),
        kind,
        state: NativeDecisionStateV1::Pending,
        submitted: None,
        can_accept: true,
        can_decline: true,
        unavailable_reason: None,
        content_digest: native_decision_content_digest(kind, Some(&content)),
        content: Some(content),
        requested_at: now,
        expires_at: now + 120,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decision_is_bound_to_one_live_command() {
        let request = json!({"session_id":"s","cwd":"/tmp","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"make"}});
        let path = Path::new("/tmp");
        assert!(review(&request, "other", path).is_none());
        assert!(review(&request, "s", Path::new("/")).is_none());
        let mut wider = request.clone();
        wider["tool_input"]["dangerouslyDisableSandbox"] = json!(true);
        assert!(review(&wider, "s", path).is_none());
        for (decision, expected) in [
            (NativeDecisionV1::Accept, 1),
            (NativeDecisionV1::Decline, 2),
        ] {
            let r = review(&request, "s", path).unwrap();
            let (stream, mut reader) = UnixStream::pair().unwrap();
            let mut p = Pending {
                review: r.clone(),
                stream,
            };
            assert!(!p.answer(&r.review_ref, "wrong", decision, r.requested_at));
            assert!(!p.answer(&r.review_ref, &r.content_digest, decision, r.expires_at));
            assert!(p.answer(&r.review_ref, &r.content_digest, decision, r.requested_at));
            assert!(!p.answer(&r.review_ref, &r.content_digest, decision, r.requested_at));
            let mut byte = [0];
            reader.read_exact(&mut byte).unwrap();
            assert_eq!(byte, [expected]);
        }
    }

    #[test]
    #[ignore = "uses installed Claude subscription, observes only, never answers"]
    fn live_claude_prompt_without_answer() {
        let listener = Listener::new().unwrap();
        let exe = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("pastey");
        let settings = json!({"hooks":listener.settings(&exe).unwrap()});
        let session = uuid::Uuid::new_v4().to_string();
        let dir = std::fs::canonicalize(std::env::var("MARIS_TEST_FOLDER").unwrap()).unwrap();
        let mut child = std::process::Command::new("claude")
            .current_dir(&dir)
            .args([
                "-p",
                "--output-format",
                "json",
                "--session-id",
                &session,
                "--tools",
                "Bash",
                "--permission-mode",
                "default",
                "--settings",
                &settings.to_string(),
                "Use Bash to run exactly /usr/bin/printf maris-test. If denied stop.",
            ])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut seen = false;
        for _ in 0..600 {
            if let Some(pending) = listener.receive(&session, &dir) {
                seen = pending.review.content.as_ref().unwrap().command.as_deref()
                    == Some("/usr/bin/printf maris-test");
                drop(pending);
            }
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if child.try_wait().unwrap().is_none() {
            let _ = child.kill();
        }
        let out = child.wait_with_output().unwrap();
        assert!(seen, "no matching request received");
        let result: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(result["permission_denials"]
            .as_array()
            .is_some_and(|items| !items.is_empty()));
    }
}
