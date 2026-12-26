//! What this Host's user does with phones at the desk (Settings → Devices &
//! trust → Companions): show the pairing code, add a phone that asks after
//! comparing its fingerprint, choose what asks for Face ID, Revoke, Forget.
//! These are the only ways a grant is made, changed or ended; nothing the
//! phone sends reaches them.

use maris_companion::StepUpPolicyV1;
use qrcode::{render::svg, EcLevel, QrCode};
use serde::Serialize;

use super::{
    CompanionGrantViewV1, CompanionPairingV1, CompanionRefusalV1, GrantCompanionV1,
    PendingEnrollmentViewV1,
};
use crate::{
    error::{AppError, AppResult},
    host_runtime::HostRuntime as AppState,
    storage,
};

/// Companions in the product: the desk shows them, and a phone running the
/// Companion app can pair. Turning this off hides them again; test builds
/// (the tests and the UI bridge) always have them.
const COMPANIONS: bool = true;

pub(crate) fn companions_available() -> bool {
    COMPANIONS || cfg!(test)
}

/// The pairing window as the desk shows it: the QR code a phone scans to
/// pair (the ticket and the code), and the code for a ticket pasted as text.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShownPairingV1 {
    pub(crate) code: String,
    pub(crate) expires_at: i64,
    /// The ticket as text, for a phone that cannot scan.
    pub(crate) ticket: String,
    /// The ticket and the code as an SVG QR code.
    pub(crate) qr_svg: String,
}

/// A paired phone and, if it was added, its grant.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompanionPhoneV1 {
    pub(crate) phone_host_ref: String,
    pub(crate) device_name: String,
    pub(crate) paired_at: i64,
    /// A link from it is open now.
    pub(crate) connected: bool,
    /// Its user is signed in to the app on it now.
    pub(crate) signed_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) companion: Option<CompanionGrantViewV1>,
    /// The relay its notifications go through, when it turned them on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) push_relay: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompanionsV1 {
    /// Whether this build offers Companions; the section shows only then.
    pub(crate) available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pairing: Option<ShownPairingV1>,
    /// Phones that asked to be added, waiting for this user.
    pub(crate) waiting: Vec<PendingEnrollmentViewV1>,
    pub(crate) phones: Vec<CompanionPhoneV1>,
}

fn refused(refusal: CompanionRefusalV1) -> AppError {
    AppError::InvalidInput(refusal.message)
}

fn shown(pairing: CompanionPairingV1) -> AppResult<ShownPairingV1> {
    // The ticket and the code: a scan pairs without typing.
    let scan = maris_link::wire::encode_scan(&pairing.ticket, &pairing.code);
    let code = QrCode::with_error_correction_level(scan.as_bytes(), EcLevel::M).map_err(|_| {
        AppError::InvalidInput("This computer's ticket does not fit in a QR code.".into())
    })?;
    let qr_svg = code
        .render::<svg::Color<'_>>()
        .quiet_zone(true)
        .min_dimensions(240, 240)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Ok(ShownPairingV1 {
        code: pairing.code,
        expires_at: pairing.expires_at,
        ticket: pairing.ticket,
        qr_svg,
    })
}

/// Everything the Companions section shows.
pub(crate) fn companions(state: &AppState) -> AppResult<CompanionsV1> {
    let now = storage::now_ts();
    let pairing = super::link::shown_companion_pairing(state)
        .map(shown)
        .transpose()?;
    let grants = state
        .companion
        .lock()
        .list(&state.paths, now)
        .map_err(refused)?;
    let (waiting, connected) = {
        let mut companion = state.companion.lock();
        (
            companion.pending_enrollments(now),
            companion.connected_phones(now),
        )
    };
    let relays = super::push::relays(state);
    let phones = storage::list_companion_devices(&state.paths)?
        .into_iter()
        .map(|device| {
            let companion = grants
                .iter()
                .find(|grant| grant.phone_host_ref == device.phone_host_ref)
                .cloned();
            (device, companion)
        })
        .map(|(device, companion)| CompanionPhoneV1 {
            connected: connected.contains_key(&device.phone_host_ref),
            signed_in: connected
                .get(&device.phone_host_ref)
                .copied()
                .unwrap_or(false),
            push_relay: companion
                .as_ref()
                .and_then(|grant| relays.get(&grant.grant_id).cloned()),
            companion,
            phone_host_ref: device.phone_host_ref,
            device_name: device.device_name,
            paired_at: device.paired_at,
        })
        .collect();
    Ok(CompanionsV1 {
        available: companions_available(),
        pairing,
        waiting,
        phones,
    })
}

/// Shows a new pairing code and QR code, replacing one still shown.
pub(crate) fn open_pairing(state: &AppState) -> AppResult<CompanionsV1> {
    if !companions_available() {
        return Err(AppError::InvalidInput(
            "Phones are not available in this version of Maris yet.".into(),
        ));
    }
    shown(super::link::open_companion_pairing(state)?)?;
    companions(state)
}

pub(crate) fn close_pairing(state: &AppState) -> AppResult<CompanionsV1> {
    state.companion.lock().close_pairing();
    companions(state)
}

/// Adds a waiting phone as a Companion, after consent and the fingerprint.
pub(crate) fn grant(state: &AppState, request: &GrantCompanionV1) -> AppResult<CompanionsV1> {
    state
        .companion
        .lock()
        .grant(&state.paths, request, storage::now_ts())
        .map_err(refused)?;
    companions(state)
}

pub(crate) fn revoke(state: &AppState, grant_id: &str) -> AppResult<CompanionsV1> {
    state
        .companion
        .lock()
        .revoke(&state.paths, grant_id, storage::now_ts())
        .map_err(refused)?;
    companions(state)
}

pub(crate) fn set_step_up_policy(
    state: &AppState,
    grant_id: &str,
    policy: StepUpPolicyV1,
) -> AppResult<CompanionsV1> {
    state
        .companion
        .lock()
        .set_step_up_policy(&state.paths, grant_id, policy)
        .map_err(refused)?;
    companions(state)
}

/// Turns a phone's notifications from this computer off; the phone can turn
/// them on again.
pub(crate) fn turn_off_push(state: &AppState, grant_id: &str) -> AppResult<CompanionsV1> {
    super::push::turn_off(state, grant_id)?;
    companions(state)
}

pub(crate) fn forget(state: &AppState, phone_host_ref: &str) -> AppResult<CompanionsV1> {
    if !state
        .companion
        .lock()
        .forget_phone(&state.paths, phone_host_ref, storage::now_ts())
        .map_err(refused)?
    {
        return Err(AppError::NotFound(
            "That phone is not paired with this computer.".into(),
        ));
    }
    super::items::forget_phone(state, phone_host_ref)?;
    companions(state)
}

#[cfg(test)]
mod tests;
