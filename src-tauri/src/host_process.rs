//! Host-owned launch of macOS `sandbox-exec`.
//!
//! The execution backend renders its own Seatbelt profile; this module only
//! verifies the system `sandbox-exec` it launches through and builds that
//! command.

#[cfg(target_os = "macos")]
use std::{fs, path::Path, process::Command};

#[cfg(target_os = "macos")]
use crate::error::{AppError, AppResult};

/// Verifies the stable Host-owned `sandbox-exec` launch dependency. The
/// caller owns any higher-level availability or semantic-profile proof.
#[cfg(target_os = "macos")]
pub(crate) fn macos_sandbox_exec_identity() -> AppResult<String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let path = Path::new("/usr/bin/sandbox-exec");
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.uid() != 0
        || metadata.permissions().mode() & 0o022 != 0
    {
        return Err(AppError::InvalidInput(
            "macOS sandbox-exec identity is unsafe.".into(),
        ));
    }
    Ok(blake3::hash(&fs::read(path)?).to_hex().to_string())
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_sandbox_exec_command(
    profile: String,
    executable: &Path,
    argv: &[String],
) -> AppResult<Command> {
    let _identity = macos_sandbox_exec_identity()?;
    let mut command = Command::new("/usr/bin/sandbox-exec");
    command.arg("-p").arg(profile).arg(executable).args(argv);
    Ok(command)
}
