//! Locate the Host installation. Never run npx, a workspace-local shim or a
//! shell command assembled from a peer's input.
use super::*;
use crate::native_agent::sessions::bounded_output;
use std::{fs, process::Command};

pub(super) const SUPPORTED: &str = "DSH 0.3.0-rc.2 or 0.3.0-rc.4 with the ACP profile";
const TIMEOUT: Duration = Duration::from_secs(15);

fn installed() -> Option<(PathBuf, &'static str)> {
    #[cfg(test)]
    return std::env::var_os("MARIS_TEST_DSH").map(|p| (p.into(), "cli"));
    #[cfg(not(test))]
    {
        let mut dirs = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|d| d.is_absolute())
            .collect::<Vec<_>>();
        #[cfg(unix)]
        dirs.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]);
        for dir in dirs {
            for file in if cfg!(windows) {
                &["dsh.exe", "dsh.cmd"][..]
            } else {
                &["dsh"][..]
            } {
                let path = dir.join(file);
                if path.is_file() {
                    return Some((path, "cli"));
                }
            }
        }
        #[cfg(target_os = "macos")]
        for dir in std::iter::once(PathBuf::from("/Applications"))
            .chain(std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Applications")))
        {
            let path = dir.join("DeepSeek Harness.app/Contents/Resources/runtime/cli/bin/dsh");
            if path.is_file() {
                return Some((path, "desktop"));
            }
        }
        None
    }
}

fn output(program: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    String::from_utf8(bounded_output(cmd, TIMEOUT)?).ok()
}

pub(super) fn probe() -> (Option<PathBuf>, CapabilityAvailabilityV1) {
    use NativeAgentCapabilityStateV1::*;
    let Some((program, backend)) = installed() else {
        return (
            None,
            CapabilityAvailabilityV1 {
                state: Unavailable,
                reason: Some("native_agent_not_installed"),
                detail: Some(format!("Install {SUPPORTED}.")),
                backend: None,
            },
        );
    };
    let version = output(&program, &["--version"]);
    let report = version_report(version.as_deref(), backend);
    ((report.state == Available).then_some(program), report)
}

fn version_report(version: Option<&str>, backend: &'static str) -> CapabilityAvailabilityV1 {
    use NativeAgentCapabilityStateV1::*;
    let (state, reason, detail) = match version.map(str::trim) {
        None => (
            Unavailable,
            Some("native_agent_probe_failed"),
            format!("DSH failed to start. Check {SUPPORTED}."),
        ),
        Some(v @ ("0.3.0-rc.2" | "0.3.0-rc.4")) => (
            Available,
            None,
            format!("DSH {v} · ACP. Authentication is checked by DSH at run time."),
        ),
        _ => (
            Incompatible,
            Some("native_agent_incompatible"),
            format!("Incompatible DSH. Use {SUPPORTED}."),
        ),
    };
    CapabilityAvailabilityV1 {
        state,
        reason,
        detail: Some(detail),
        backend: Some(backend),
    }
}

#[test]
fn only_verified_releases_can_launch() {
    use NativeAgentCapabilityStateV1::*;
    for version in ["0.3.0-rc.2", "0.3.0-rc.4\n"] {
        assert_eq!(version_report(Some(version), "cli").state, Available);
    }
    for version in ["0.3.0-rc.3", "0.4.0", "", "0.3.0-rc.4-local"] {
        let report = version_report(Some(version), "cli");
        assert_eq!(report.state, Incompatible);
        assert!(report.detail.unwrap().contains(SUPPORTED));
    }
    assert_eq!(version_report(None, "cli").state, Unavailable);
}

pub(super) fn program() -> AppResult<PathBuf> {
    let (path, report) = probe();
    path.ok_or_else(|| AppError::InvalidInput(report.detail.unwrap_or_default()))
}

// Private, invocation-scoped Cordis overlay. No change to the native profile.
// No credentials, prompts, transcript or Source tokens go in these files.
pub(super) struct Overlay(PathBuf);
impl Drop for Overlay {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Overlay {
    pub(super) fn new(request: Value) -> AppResult<Self> {
        let dir = std::env::temp_dir().join(format!("maris-dsh-{}", uuid::Uuid::new_v4()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
        let overlay = Self(dir);
        fs::write(overlay.0.join("observe.mjs"), include_str!("observe.mjs"))?;
        fs::write(
            overlay.0.join("request.json"),
            serde_json::to_vec(&request)?,
        )?;
        let disable = if request["live"] == true {
            ""
        } else {
            "- id: acp-app-startup\n  disabled: true\n- id: acp\n  disabled: true\n"
        };
        fs::write(
            overlay.0.join("observe.yml"),
            format!("{disable}- insert:\n    - id: maris-observer\n      name: './observe.mjs'\n"),
        )?;
        Ok(overlay)
    }
    pub(super) fn command(&self, program: &Path) -> Command {
        let mut cmd = Command::new(program);
        cmd.args(["acp", "--patch"]).arg(self.0.join("observe.yml"));
        cmd
    }
}

pub(in crate::native_agent) fn query(request: Value) -> AppResult<Value> {
    let program = program()?;
    let patch = Overlay::new(request)?;
    bounded_output(patch.command(&program), TIMEOUT)
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| {
            invalid("DSH Session or model query unavailable. Check the ACP profile and version.")
        })
}

// Read only the two identifiers in the composed ACP row. Never log or
// forward the dump (other plugins may have private configuration).
pub(in crate::native_agent) fn default_route() -> Option<(String, String)> {
    let dump = output(&program().ok()?, &["acp", "--dump-config"])?;
    let row = dump.split("\n- ").find(|s| s.starts_with("id: acp\n"))?;
    let field = |key: &str| {
        crate::native_agent::agent_config::config_value(
            row.lines()
                .find_map(|line| line.strip_prefix(key))?
                .trim_matches(['\'', '"']),
        )
    };
    Some((field("    provider: ")?, field("    model: ")?))
}
