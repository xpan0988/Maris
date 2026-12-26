//! DeepSeek Harness. Two entry points share the adapter: a conversation in
//! an admitted folder, or an explicitly inspected Session (needs Sessions too).
use super::*;
use crate::native_agent::{
    NativeSessionOptionsV1, CONVERSATION_INVOKE_PROTOCOLS, MAX_TASK_BYTES, OPTIONS_INVOKE_PROTOCOLS,
};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

mod acp;
pub(in crate::native_agent) mod runtime;

pub(crate) const CONVERSATION: &str = "agent.coding.dsh";
pub(crate) const SESSION: &str = "agent.coding.dsh_session";

fn invalid(s: &str) -> AppError {
    AppError::InvalidInput(s.into())
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    workspace: String,
    task: String,
    resume: bool,
    options: NativeSessionOptionsV1,
    session_id: Option<String>,
    marker: Option<String>,
}

pub(crate) fn input(
    folder: &str,
    task: &str,
    resume: bool,
    options: &NativeSessionOptionsV1,
    selection: Option<(&str, &str)>,
) -> AppResult<OpaqueCapabilityPayloadV1> {
    let parsed = Input {
        workspace: folder.into(),
        task: task.into(),
        resume,
        options: options.clone(),
        session_id: selection.map(|s| s.0.into()),
        marker: selection.map(|s| s.1.into()),
    };
    parsed.validate(selection.is_some())?;
    let input = OpaqueCapabilityPayloadV1::new(serde_json::to_value(parsed)?);
    input.validate()?;
    Ok(input)
}

impl Input {
    fn validate(&self, existing: bool) -> AppResult<()> {
        if self.task.trim().is_empty() || self.task.len() > MAX_TASK_BYTES {
            return Err(invalid("DSH needs a nonempty task within the input limit."));
        }
        match (&self.session_id, &self.marker) {
            (Some(id), Some(marker))
                if existing
                    && !self.resume
                    && NativeSessionRefV1::named("dsh", id).is_some()
                    && marker.len() == 64
                    && marker.bytes().all(|b| b.is_ascii_hexdigit()) => {}
            (None, None) if !existing => {}
            _ => return Err(invalid("Inspect this DSH session again before continuing.")),
        }
        self.options.validate()
    }
    fn parse(payload: &OpaqueCapabilityPayloadV1, existing: bool) -> AppResult<Self> {
        let parsed: Self = serde_json::from_value(payload.value().clone())
            .map_err(|_| invalid("Invalid DSH input."))?;
        parsed.validate(existing)?;
        Ok(parsed)
    }
    fn folder(&self) -> AppResult<PathBuf> {
        Path::new(&self.workspace)
            .canonicalize()
            .ok()
            .filter(|p| p.is_dir())
            .ok_or_else(|| invalid("DSH workspace unavailable."))
    }
}

#[derive(Default)]
pub(in crate::native_agent) struct Adapter {
    existing: bool,
    runs: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    cached: Mutex<Option<(Instant, CapabilityAvailabilityV1)>>,
}
impl Adapter {
    pub(in crate::native_agent) fn session() -> Self {
        Self {
            existing: true,
            ..Self::default()
        }
    }
}
impl NativeCapabilityAdapterV1 for Adapter {
    fn capability_id(&self) -> &'static str {
        if self.existing {
            SESSION
        } else {
            CONVERSATION
        }
    }
    fn display_name(&self) -> &'static str {
        "DeepSeek"
    }
    fn availability(&self) -> NativeAgentCapabilityStateV1 {
        self.availability_report().state
    }
    fn availability_report(&self) -> CapabilityAvailabilityV1 {
        let mut cached = self.cached.lock();
        if let Some((time, report)) = cached.as_ref() {
            if time.elapsed() < Duration::from_secs(30) {
                return report.clone();
            }
        }
        let report = runtime::probe().1;
        *cached = Some((Instant::now(), report.clone()));
        report
    }
    fn supported_protocols(&self) -> &'static [&'static str] {
        if self.existing {
            &OPTIONS_INVOKE_PROTOCOLS
        } else {
            &CONVERSATION_INVOKE_PROTOCOLS
        }
    }
    fn peer_folder_use(&self) -> Option<PeerFolderUseV1> {
        Some(if self.existing {
            PeerFolderUseV1::ContinueSession
        } else {
            PeerFolderUseV1::Run
        })
    }
    fn resolve_peer_input(
        &self,
        payload: &OpaqueCapabilityPayloadV1,
        shared: &[(String, PathBuf)],
    ) -> AppResult<Option<OpaqueCapabilityPayloadV1>> {
        let mut parsed = Input::parse(payload, self.existing)?;
        // On the wire workspace is exclusively a share reference, never a path.
        let (_, dir) = shared
            .iter()
            .find(|(key, _)| *key == parsed.workspace)
            .ok_or_else(|| invalid("DSH requires an authorised shared folder."))?;
        parsed.workspace = dir.to_string_lossy().into_owned();
        Ok(Some(OpaqueCapabilityPayloadV1::new(serde_json::to_value(
            parsed,
        )?)))
    }
    fn prepare(&self, payload: &OpaqueCapabilityPayloadV1) -> AppResult<PreparedInvocationV1> {
        let parsed = Input::parse(payload, self.existing)?;
        let folder = parsed.folder()?;
        Ok(PreparedInvocationV1 {
            identity_digest: payload.digest(),
            exclusivity: parsed
                .session_id
                .as_ref()
                .map(|id| ExclusivityKeyV1::new(SESSION, id)),
            label: folder
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("workspace")
                .into(),
            conversation: Some(PreparedConversationV1 {
                scope: parsed
                    .session_id
                    .unwrap_or_else(|| folder.to_string_lossy().into_owned()),
                continue_existing: parsed.resume,
            }),
            host_workspace: Some(folder),
        })
    }
    fn start(
        &self,
        task_id: &str,
        payload: &OpaqueCapabilityPayloadV1,
        conversation: Option<NativeConversationV1>,
    ) -> AppResult<StartedInvocationV1> {
        let mut parsed = Input::parse(payload, self.existing)?;
        let folder = parsed.folder()?;
        if parsed.resume {
            let saved = conversation.as_ref().and_then(|c| c.continuation.as_ref())
                .ok_or_else(|| invalid(
                    "No DSH session to resume. Inspect the saved session or start a new conversation.",
                ))?;
            parsed.session_id = Some(
                self.native_session(saved)
                    .ok_or_else(|| invalid("Saved DSH identity unavailable."))?
                    .session_id,
            );
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.runs.lock().insert(task_id.into(), stop.clone());
        Ok(StartedInvocationV1 {
            conversation: None,
            session_reused: false,
            recovery: None,
            run: Box::new(Run {
                parsed,
                folder,
                tools: conversation.and_then(|c| c.tools),
                stop,
                runs: self.runs.clone(),
                task_id: task_id.into(),
            }),
        })
    }
    fn cancel(&self, id: &str) -> AppResult<()> {
        self.runs
            .lock()
            .get(id)
            .ok_or_else(|| invalid("DSH task is no longer observed."))?
            .store(true, Ordering::Release);
        Ok(())
    }
    fn release(&self, id: &str) {
        let _ = self.cancel(id);
    }
    fn shutdown(&self) {
        for stop in self.runs.lock().values() {
            stop.store(true, Ordering::Release)
        }
    }
    // acp-app owns stdin EOF shutdown and disposes its sessions on disconnect.
    fn native_execution_ends_with_pastey(&self) -> bool {
        true
    }
    fn native_session(&self, saved: &OpaqueCapabilityPayloadV1) -> Option<NativeSessionRefV1> {
        NativeSessionRefV1::named("dsh", saved.value()["sessionId"].as_str()?)
    }
}

struct Run {
    parsed: Input,
    folder: PathBuf,
    tools: Option<crate::sources::SourceToolsV1>,
    stop: Arc<AtomicBool>,
    runs: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    task_id: String,
}
impl Drop for Run {
    fn drop(&mut self) {
        self.runs.lock().remove(&self.task_id);
    }
}
impl NativeInvocationRunV1 for Run {
    fn run(&mut self, progress: &dyn NativeInvocationProgressV1) -> NativeInvocationOutcomeV1 {
        acp::execute(self, progress)
    }
    fn wait_until_observation_lost(&self) {} // execute has reaped the child
}
