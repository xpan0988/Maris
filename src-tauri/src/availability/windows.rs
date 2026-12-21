use std::{io, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::System::{Power::*, Registry::*};

pub(super) fn login(change: Option<bool>) -> Result<bool, String> {
    let key = windows_sys::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = windows_sys::core::w!("Maris.Host");
    let mut command = [0u16; 261];
    let mut bytes = size_of_val(&command) as u32;
    // The registry buffers are UTF-16, sizes are bytes and include the terminator.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            command.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let present = match read {
        0 => true,
        2 => false,
        code => return Err(io::Error::from_raw_os_error(code as i32).to_string()),
    };
    if change.is_none() || change == Some(present) {
        return Ok(present);
    }
    let result = if present {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) }
    } else {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let value: Vec<u16> = std::iter::once(34)
            .chain(exe.as_os_str().encode_wide())
            .chain([34, 0])
            .collect();
        if value.len() > 260 {
            return Err("Move Maris to a shorter path for Windows login startup.".into());
        }
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        }
    };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32).to_string());
    }
    Ok(!present)
}

// One dedicated observer thread per invocation. Restore that same thread on exit.
pub(crate) struct Awake(EXECUTION_STATE, std::marker::PhantomData<*mut ()>);
pub(crate) fn hold(dir: &Path) -> Option<Awake> {
    if !dir.join("keep-awake").is_file() {
        return None;
    }
    let prior = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
    if prior == 0 {
        eprintln!("Windows could not prevent idle sleep");
        return None;
    }
    Some(Awake(prior, std::marker::PhantomData))
}
impl Drop for Awake {
    fn drop(&mut self) {
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | self.0);
        }
    }
}
