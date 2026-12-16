//! The phone Companion's Rust side. It holds no authority: every action is
//! a request a Host checks (docs/research/mobile-product-definition.md).
//! The phone core (`maris-phone`) does the work; `phone` is what the
//! screens call.

mod phone;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let phone = phone::Phone::load(app.handle())?;
            app.manage(phone);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            phone::phone_status,
            phone::pair_host,
            phone::unlock_host,
            phone::lock_hosts,
            phone::host_call,
            phone::forget_host,
        ])
        .run(tauri::generate_context!())
        .expect("the Companion shell could not start");
}
