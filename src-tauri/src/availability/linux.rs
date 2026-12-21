use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};

pub(super) fn entry(path: &Path) -> Result<String, String> {
    let path = path.to_str().ok_or("Login startup requires a UTF-8 path")?;
    if !path.starts_with('/') || path.chars().any(char::is_control) {
        return Err("Invalid login path".into());
    }
    // Exec quoting is parsed after Desktop Entry string escapes. Percent
    // field codes cannot safely appear inside a quoted argument.
    if path.contains('%') {
        return Err("Move Maris to a path without % for login startup.".into());
    }
    let mut quoted = String::new();
    for c in path.chars() {
        if matches!(c, '"' | '$' | '\\' | '`') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    let value = quoted.replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Maris\nExec=\"{value}\"\nTerminal=false\n"
    ))
}

#[cfg(target_os = "linux")]
pub(crate) struct Awake(Child);
#[cfg(target_os = "linux")]
pub(crate) fn hold(dir: &Path) -> Option<Awake> {
    if !dir.join("keep-awake").is_file() {
        return None;
    }
    // EOF also releases the idle inhibitor if Maris crashes.
    Command::new("/usr/bin/systemd-inhibit")
        .args([
            "--what=idle",
            "--mode=block",
            "--who=Maris",
            "--why=Agent turn",
            "/bin/cat",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map(Awake)
        .map_err(|e| eprintln!("Idle inhibitor unavailable: {e}"))
        .ok()
}
#[cfg(target_os = "linux")]
impl Drop for Awake {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        for _ in 0..10 {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
