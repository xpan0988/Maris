//! The Companion app's native pieces (iOS), behind one plugin handle that
//! only the app's Rust calls:
//! - `scan_code`: the camera reads a QR code (a pairing ticket); where there
//!   is no camera (the simulator) the user picks a photo of the code.
//! - `register_push`: notification permission, this phone's APNs token, and
//!   the relay's send capability for it.
//! - `shared_folder`: the folder the app shares with its notification
//!   extension, which reads the notification keys there.
//! - `take_tapped`: the notification the user tapped (its Host and item).
//! - `launch::catch` / `launch::take`: the `maris://` link a cold start was
//!   opened with, which tao does not pass on.

use serde::{de::DeserializeOwned, Deserialize};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_maris_native);

#[cfg(target_os = "ios")]
pub mod launch;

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

    /// The relay's send capability for this phone's push token, after the
    /// user allowed notifications. Blocks: call it off the async runtime.
    pub fn register_push(&self, relay_url: &str) -> Result<String, String> {
        self.run::<Registered>("registerPush", serde_json::json!({ "relayUrl": relay_url }))
            .map(|registered| registered.send_capability)
    }

    pub fn shared_folder(&self) -> Result<std::path::PathBuf, String> {
        self.run::<Folder>("sharedFolder", serde_json::json!({})).map(|folder| folder.path.into())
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
