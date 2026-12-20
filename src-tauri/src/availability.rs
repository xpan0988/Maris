//! User opt-in. The assertion belongs to one executing native turn.
use crate::host_runtime::HostRuntime;
use std::{fs, path::Path, sync::Arc};

#[cfg(target_os = "macos")]
fn login_file() -> Result<std::path::PathBuf, String> {
    Ok(dirs::home_dir()
        .ok_or("Home folder unavailable")?
        .join("Library/LaunchAgents/com.maris.host-login.plist"))
}

#[cfg(target_os = "macos")]
fn login_entry(exe: &Path) -> Result<String, String> {
    let path = exe
        .to_str()
        .ok_or("Invalid app location")?
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>com.maris.host-login</string>
<key>ProgramArguments</key><array><string>{path}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>"#
    ))
}

#[tauri::command]
pub fn host_availability(
    state: tauri::State<'_, Arc<HostRuntime>>,
    login: Option<bool>,
    awake: Option<bool>,
    prompts: Option<bool>,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        let file = login_file()?;
        let marker = state.paths.app_data_dir.join("keep-awake");
        let relay = state.paths.app_data_dir.join("claude-bash-prompts");
        if let Some(enable) = prompts {
            update(&relay, enable, b"enabled").map_err(|e| e.to_string())?;
        }
        if let Some(enable) = login {
            let entry = login_entry(&std::env::current_exe().map_err(|e| e.to_string())?)?;
            if enable {
                fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
            }
            update(&file, enable, entry.as_bytes()).map_err(|e| e.to_string())?;
        }
        if let Some(enable) = awake {
            update(&marker, enable, b"enabled").map_err(|e| e.to_string())?;
        }
        Ok(serde_json::json!({"login":file.is_file(),"awake":marker.is_file(),"prompts":relay.is_file()}))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, login, awake, prompts);
        Ok(serde_json::Value::Null)
    }
}

#[cfg(any(test, target_os = "macos"))]
fn update(file: &Path, enabled: bool, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if enabled {
        let mut out = fs::File::create_new(file)?;
        if let Err(err) = out.write_all(bytes) {
            let _ = fs::remove_file(file);
            return Err(err);
        }
    } else if file.try_exists()? {
        fs::remove_file(file)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub struct Awake(std::process::Child);

#[cfg(target_os = "macos")]
impl Drop for Awake {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(target_os = "macos")]
pub fn hold(dir: &Path) -> Option<Awake> {
    if !dir.join("keep-awake").is_file() {
        return None;
    }
    std::process::Command::new("/usr/bin/caffeinate")
        .args(["-i", "-w", &std::process::id().to_string()])
        .spawn()
        .map(Awake)
        .map_err(|err| eprintln!("Could not prevent idle sleep: {err}"))
        .ok()
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn login_and_idle_hold_are_opt_in() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    assert!(login_entry(Path::new("/A & B"))
        .unwrap()
        .contains("/A &amp; B"));
    assert!(hold(&dir).is_none());
    let marker = dir.join("keep-awake");
    update(&marker, true, b"enabled").unwrap();
    assert!(update(&marker, true, b"replace").is_err());
    let mut guard = hold(&dir).unwrap();
    assert!(guard.0.try_wait().unwrap().is_none());
    drop(guard);
    update(&marker, false, b"").unwrap();
    assert!(hold(&dir).is_none());
    fs::remove_dir(dir).unwrap();
}
