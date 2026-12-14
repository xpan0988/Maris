//! The phone Companion's Rust core entry. It holds no authority: every
//! action is a request a Host checks (docs/research/mobile-product-definition.md).

use maris_companion::{
    certificate_message, CompanionCommandV1, SessionKeyPair, StepUpPolicyV1, SESSION_SCHEMA,
};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreStatusV1 {
    protocol: &'static str,
    platform: &'static str,
    session_key_fingerprint: String,
    self_check: String,
}

/// Reports the protocol core this build carries, and exercises it once: makes
/// an app-session key, signs a request with it, and checks the default
/// step-up policy, so the shell proves the shared core runs on this device.
#[tauri::command]
fn companion_core_status() -> Result<CoreStatusV1, String> {
    let session = SessionKeyPair::generate().map_err(|error| error.message().to_owned())?;
    let key = session.public_key();
    let _certificate_bytes = certificate_message(&[0; 32], &key, 0, 1);
    let request = session.sign_request("self-check", "attempt-1", None, CompanionCommandV1::Attention, None);
    let direct_asks = StepUpPolicyV1::default().requires(CompanionCommandV1::AcceptRequest { review_id: "r".into() }.class());
    let fingerprint: String = key[..6].iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(CoreStatusV1 {
        protocol: SESSION_SCHEMA,
        platform: std::env::consts::OS,
        session_key_fingerprint: fingerprint,
        self_check: if !request.signature.is_empty() && direct_asks { "ok".into() } else { "failed".into() },
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![companion_core_status])
        .run(tauri::generate_context!())
        .expect("the Companion shell could not start");
}
