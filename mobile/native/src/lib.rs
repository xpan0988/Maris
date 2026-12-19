//! The Companion app's native pieces (iOS), behind one plugin handle that
//! only the app's Rust calls:
//! - `scan_code`: the camera reads a QR code (a pairing ticket); where there
//!   is no camera (the simulator) the user picks a photo of the code.
//! - `register_push`: notification permission, this phone's APNs token, and
//!   the relay's send capability for it.
//! - `shared_folder`: the folder the app shares with its notification
//!   extension, which reads the notification keys there.
//! - `take_tapped`: the notification the user tapped (its Host and item).
//! - `read_secret` / `write_secret` / `delete_secret`: the phone's secrets
//!   in the Keychain, on this device only; `shared` ones in the App Group's
//!   access group, which the notification extension reads.
//! - `companion_key` / `companion_sign`: the Companion key in the Secure
//!   Enclave, behind Face ID, Touch ID or the passcode; presence is asked
//!   once per app session (`end_presence` ends it) or fresh for a step-up.
//!   `confirm_presence` asks the same where a software key stands in.
//! - `next_lifecycle`: the app's next move to the background or back, as
//!   iOS says it (not a sheet or the Face ID prompt over the app).
//! - `launch::catch` / `launch::take`: the `maris://` link a cold start was
//!   opened with, which tao does not pass on.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{de::DeserializeOwned, Deserialize};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_maris_native);

#[cfg(target_os = "ios")]
pub mod launch;

/// Where the app moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Background,
    Foreground,
}

/// The native side, where there is one.
pub struct Native<R: Runtime> {
    #[cfg(target_os = "ios")]
    handle: tauri::plugin::PluginHandle<R>,
    #[cfg(not(target_os = "ios"))]
    _runtime: std::marker::PhantomData<fn() -> R>,
}

#[derive(Deserialize)]
struct Scanned {
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Registered {
    send_capability: String,
}

#[derive(Deserialize)]
struct Folder {
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tapped {
    host_ref: String,
    item_id: String,
}

#[derive(Deserialize)]
struct Secret {
    found: bool,
    value: String,
}

#[derive(Deserialize)]
struct EnclaveKey {
    enclave: bool,
    #[serde(rename = "publicKey")]
    public_key: String,
}

#[derive(Deserialize)]
struct Signed {
    signature: String,
    declined: String,
}

#[derive(Deserialize)]
struct Asked {
    asked: bool,
    declined: String,
}

/// Why the Companion key did not sign.
#[derive(Debug)]
pub enum NotSigned {
    /// The user did not confirm it is them; the message is for them.
    Declined(String),
    /// The key or the phone failed.
    Failed(String),
}

fn bytes(text: &str) -> Result<Vec<u8>, String> {
    STANDARD.decode(text).map_err(|_| "The phone answered something unreadable.".to_owned())
}

impl<R: Runtime> Native<R> {
    #[allow(unused_variables)]
    fn run<T: DeserializeOwned>(&self, method: &str, args: serde_json::Value) -> Result<T, String> {
        #[cfg(target_os = "ios")]
        {
            self.handle.run_mobile_plugin(method, args).map_err(|error| error.to_string())
        }
        #[cfg(not(target_os = "ios"))]
        {
            Err("This needs the phone.".into())
        }
    }

    /// Reads a QR code: the text it holds, or an error when the user
    /// cancelled or nothing could be read. Blocks until then: call it off
    /// the async runtime.
    pub fn scan_code(&self) -> Result<String, String> {
        self.run::<Scanned>("scanCode", serde_json::json!({})).map(|scanned| scanned.text)
    }

    /// Blocks until the app next moves to the background or back. Where
    /// there is no native side, an error at once: nothing will tell.
    pub fn next_lifecycle(&self) -> Result<Lifecycle, String> {
        #[derive(Deserialize)]
        struct Phase {
            phase: String,
        }
        match self.run::<Phase>("nextLifecycle", serde_json::json!({}))?.phase.as_str() {
            "background" => Ok(Lifecycle::Background),
            "foreground" => Ok(Lifecycle::Foreground),
            other => Err(format!("Unknown phase {other}.")),
        }
    }

    /// The relay's send capability for this phone's push token, after the
    /// user allowed notifications. Blocks: call it off the async runtime.
    pub fn register_push(&self, relay_url: &str) -> Result<String, String> {
        self.run::<Registered>("registerPush", serde_json::json!({ "relayUrl": relay_url }))
            .map(|registered| registered.send_capability)
    }

    pub fn shared_folder(&self) -> Result<std::path::PathBuf, String> {
        self.run::<Folder>("sharedFolder", serde_json::json!({})).map(|folder| folder.path.into())
    }

    /// A secret kept in the Keychain, if there is one.
    pub fn read_secret(&self, name: &str, shared: bool) -> Result<Option<Vec<u8>>, String> {
        let secret = self.run::<Secret>("readSecret", serde_json::json!({ "name": name, "shared": shared }))?;
        secret.found.then(|| bytes(&secret.value)).transpose()
    }

    pub fn write_secret(&self, name: &str, shared: bool, value: &[u8]) -> Result<(), String> {
        let args = serde_json::json!({ "name": name, "shared": shared, "value": STANDARD.encode(value) });
        self.run::<serde_json::Value>("writeSecret", args).map(|_| ())
    }

    pub fn delete_secret(&self, name: &str, shared: bool) -> Result<(), String> {
        self.run::<serde_json::Value>("deleteSecret", serde_json::json!({ "name": name, "shared": shared })).map(|_| ())
    }

    /// The Secure Enclave Companion key's public half (X9.63), made the
    /// first time; `None` where the phone has no Secure Enclave.
    pub fn companion_key(&self) -> Result<Option<Vec<u8>>, String> {
        let key = self.run::<EnclaveKey>("companionKey", serde_json::json!({}))?;
        key.enclave.then(|| bytes(&key.public_key)).transpose()
    }

    /// A DER signature by the Secure Enclave key, once the user is there.
    /// Blocks while the system asks: call it off the async runtime's
    /// threads.
    pub fn companion_sign(&self, message: &[u8], fresh: bool, reason: &str) -> Result<Vec<u8>, NotSigned> {
        let args = serde_json::json!({ "message": STANDARD.encode(message), "fresh": fresh, "reason": reason });
        let signed = self.run::<Signed>("companionSign", args).map_err(NotSigned::Failed)?;
        if !signed.declined.is_empty() {
            return Err(NotSigned::Declined(signed.declined));
        }
        bytes(&signed.signature).map_err(NotSigned::Failed)
    }

    /// Asks for the user's presence where a software key stands in for the
    /// Secure Enclave's; whether the phone could ask. Blocks likewise.
    pub fn confirm_presence(&self, fresh: bool, reason: &str) -> Result<bool, NotSigned> {
        let args = serde_json::json!({ "message": "", "fresh": fresh, "reason": reason });
        let asked = self.run::<Asked>("confirmPresence", args).map_err(NotSigned::Failed)?;
        if !asked.declined.is_empty() {
            return Err(NotSigned::Declined(asked.declined));
        }
        Ok(asked.asked)
    }

    /// The app session ended: the next asks for the user again.
    pub fn end_presence(&self) {
        let _ = self.run::<serde_json::Value>("endPresence", serde_json::json!({}));
    }

    /// The Host and item of the notification the user last tapped, once.
    pub fn take_tapped(&self) -> Option<(String, String)> {
        let tapped = self.run::<Tapped>("takeTapped", serde_json::json!({})).ok()?;
        (!tapped.host_ref.is_empty()).then_some((tapped.host_ref, tapped.item_id))
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("maris-native")
        .setup(|app, _api| {
            #[cfg(target_os = "ios")]
            let native = Native { handle: _api.register_ios_plugin(init_plugin_maris_native)? };
            #[cfg(not(target_os = "ios"))]
            let native = Native::<R> { _runtime: std::marker::PhantomData };
            app.manage(native);
            Ok(())
        })
        .build()
}
