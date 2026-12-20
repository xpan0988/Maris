//! The phone Companion's Rust side. It holds no authority: every action is
//! a request a Host checks (docs/research/mobile-product-definition.md).
//! The phone core (`maris-phone`) does the work; `phone` is what the
//! screens call.

mod phone;

use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_maris_native::init())
        .setup(|app| {
            let phone = phone::Phone::load(app.handle())?;
            app.manage(phone);
            #[cfg(target_os = "ios")]
            follow_lifecycle(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            phone::phone_status,
            phone::pair_host,
            phone::reconnect_host,
            phone::unlock_host,
            phone::host_call,
            phone::forget_host,
            phone::scan_code,
            phone::turn_on_push,
            phone::turn_off_push,
            phone::take_link,
            phone::find_item,
            phone::send_file,
            phone::fetch_shared_item,
        ])
        .build(tauri::generate_context!())
        .expect("the Companion shell could not start");
    // Before UIKit connects the first scene, which carries a cold start's link.
    #[cfg(target_os = "ios")]
    tauri_plugin_maris_native::launch::catch();
    app.run(|app, event| {
        // A `maris://` link the system opened the app with: the screens
        // take it when they come to the front.
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        if let tauri::RunEvent::Opened { urls } = &event {
            if let Some(phone) = app.try_state::<phone::Phone>() {
                urls.iter().for_each(|url| phone.opened(url.as_str()));
                let _ = app.emit("link-opened", ());
            }
        }
        let _ = (app, event);
    });
}

/// The app's moves to the background and back, as iOS tells them, handed
/// to the phone in order: its links close when the app leaves and open
/// again when it comes back.
#[cfg(target_os = "ios")]
fn follow_lifecycle(app: tauri::AppHandle) {
    use tauri_plugin_maris_native::{Lifecycle, Native};
    let (moved, mut moves) = tokio::sync::mpsc::unbounded_channel();
    let native = app.clone();
    std::thread::spawn(move || {
        while let Ok(phase) = native.state::<Native<tauri::Wry>>().next_lifecycle() {
            if moved.send(phase).is_err() {
                break;
            }
        }
    });
    tauri::async_runtime::spawn(async move {
        while let Some(phase) = moves.recv().await {
            let phone = app.state::<phone::Phone>();
            match phase {
                Lifecycle::Background => phone.went_away().await,
                Lifecycle::Foreground => phone.came_back(&app).await,
            }
        }
    });
}
