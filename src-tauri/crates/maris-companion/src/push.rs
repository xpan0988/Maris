//! Push notifications (docs/research/mobile-product-definition.md §7.5).
//!
//! The Host tells a closed phone that something needs it through a push
//! relay, which forwards to APNs or FCM. What the relay and the platform
//! carry is sealed for the phone:
//! - **The target** the phone gives a Host it is the Companion of
//!   (`PushTargetV1`): the relay's address, the *send capability* (the
//!   phone's push token sealed under the relay's own key, opaque to the
//!   Host), and a **notification key** only the phone and that Host know.
//! - **The notice** (`PushNoticeV1`): what kind of thing, which Agent and
//!   Place, which Host and item. The Host seals it under the notification
//!   key (`seal_notice`); the phone's notification extension opens it
//!   (`open_notice`). The relay sees the capability, the sealed notice and
//!   timing; never content, and it decides nothing.
//! - **The send** (`RelaySendV1`) the Host posts to the relay.
//!
//! A notice carries no authority: acting means opening the app and acting
//! within an app session.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN},
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};

/// The version byte a sealed notice starts with.
const NOTICE_VERSION: u8 = 1;
const NOTICE_AAD: &[u8] = b"maris-companion-notice-v1";
/// The most a send capability or a relay address may hold.
pub const MAX_CAPABILITY_BYTES: usize = 1024;
pub const MAX_RELAY_URL_BYTES: usize = 512;
/// The most a sealed notice may hold, so a platform payload (4 KiB on
/// APNs) always has room for it.
pub const MAX_SEALED_NOTICE_BYTES: usize = 2048;

/// Where and how a Host reaches this phone when it is closed.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PushTargetV1 {
    /// The relay's base address: `https://…`, or `http://` to this machine
    /// (a relay the user runs beside the Host).
    pub relay_url: String,
    /// The phone's push token, sealed by the relay; only the relay opens it.
    pub send_capability: String,
    /// 32 bytes, base64: the key the Host seals notices under.
    pub notification_key: String,
}

impl PushTargetV1 {
    pub fn valid(&self) -> bool {
        relay_url_ok(&self.relay_url)
            && !self.send_capability.is_empty()
            && self.send_capability.len() <= MAX_CAPABILITY_BYTES
            && self.send_capability.bytes().all(|byte| byte.is_ascii_graphic())
            && notification_key(&self.notification_key).is_some()
    }
}

/// `https://host[:port][/path]`, or `http://` to a loopback address.
pub fn relay_url_ok(url: &str) -> bool {
    if url.len() > MAX_RELAY_URL_BYTES || url.bytes().any(|byte| !byte.is_ascii_graphic()) {
        return false;
    }
    let (secure, rest) = match url.split_once("://") {
        Some(("https", rest)) => (true, rest),
        Some(("http", rest)) => (false, rest),
        _ => return false,
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => authority.rsplit_once(':').map_or(authority, |(host, _)| host),
    };
    secure || matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn notification_key(encoded: &str) -> Option<[u8; 32]> {
    STANDARD.decode(encoded).ok()?.try_into().ok()
}

/// Makes a new notification key, base64: the phone keeps it and gives it to
/// one Host.
pub fn new_notification_key() -> String {
    let mut key = [0u8; 32];
    SystemRandom::new().fill(&mut key).expect("system randomness");
    STANDARD.encode(key)
}

/// What a notification says. Content (a command, a reply) is never in it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PushNoticeV1 {
    /// The attention kind (`request`, `approval`, `finished`, `failed`,
    /// `unknown`) or `shared` for something the Host holds for the phone.
    pub kind: String,
    pub agent: Option<String>,
    pub place: Option<String>,
    /// The Host's name, and the HostRef the phone knows it by.
    pub host_name: String,
    pub host_ref: String,
    /// The attention or shared item it is about; the app opens there.
    pub item_id: String,
    pub at: i64,
}

impl PushNoticeV1 {
    /// The line a phone shows, e.g. "Codex waits for your approval in
    /// scheduler · Mac".
    pub fn line(&self) -> String {
        let agent = self.agent.as_deref().unwrap_or("An Agent");
        let what = match self.kind.as_str() {
            "request" => format!("{agent} asks to run here"),
            "approval" => format!("{agent} waits for your approval"),
            "waiting" => format!("{agent} is waiting in its own client"),
            "finished" => format!("{agent} finished"),
            "failed" => format!("{agent} failed"),
            "unknown" => format!("{agent} ended; Maris cannot tell how"),
            "shared" => "Something was sent to this phone".to_owned(),
            _ => "Something needs you".to_owned(),
        };
        match &self.place {
            Some(place) => format!("{what} in {place} · {}", self.host_name),
            None => format!("{what} · {}", self.host_name),
        }
    }

    /// The link the app opens: `item_link`.
    pub fn deep_link(&self) -> String {
        item_link(&self.host_ref, &self.item_id)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum NoticeErrorV1 {
    BadKey,
    Malformed,
    NotOpened,
}

/// Seals `notice` under the phone's notification key: version byte, nonce,
/// then ChaCha20-Poly1305 over the JSON, base64.
pub fn seal_notice(notification_key_b64: &str, notice: &PushNoticeV1) -> Result<String, NoticeErrorV1> {
    let key = sealing_key(notification_key_b64)?;
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).map_err(|_| NoticeErrorV1::BadKey)?;
    let mut sealed = serde_json::to_vec(notice).map_err(|_| NoticeErrorV1::Malformed)?;
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(NOTICE_AAD), &mut sealed)
        .map_err(|_| NoticeErrorV1::Malformed)?;
    let mut bytes = Vec::with_capacity(1 + NONCE_LEN + sealed.len());
    bytes.push(NOTICE_VERSION);
    bytes.extend_from_slice(&nonce);
    bytes.extend_from_slice(&sealed);
    let encoded = STANDARD.encode(bytes);
    if encoded.len() > MAX_SEALED_NOTICE_BYTES {
        return Err(NoticeErrorV1::Malformed);
    }
    Ok(encoded)
}

/// Opens a sealed notice on the phone. Anything altered, or sealed under
/// another key, does not open.
pub fn open_notice(notification_key_b64: &str, sealed: &str) -> Result<PushNoticeV1, NoticeErrorV1> {
    let key = sealing_key(notification_key_b64)?;
    if sealed.len() > MAX_SEALED_NOTICE_BYTES {
        return Err(NoticeErrorV1::Malformed);
    }
    let bytes = STANDARD.decode(sealed).map_err(|_| NoticeErrorV1::Malformed)?;
    if bytes.len() < 1 + NONCE_LEN || bytes[0] != NOTICE_VERSION {
        return Err(NoticeErrorV1::Malformed);
    }
    let nonce: [u8; NONCE_LEN] = bytes[1..1 + NONCE_LEN].try_into().map_err(|_| NoticeErrorV1::Malformed)?;
    let mut body = bytes[1 + NONCE_LEN..].to_vec();
    let opened = key
        .open_in_place(Nonce::assume_unique_for_key(nonce), Aad::from(NOTICE_AAD), &mut body)
        .map_err(|_| NoticeErrorV1::NotOpened)?;
    serde_json::from_slice(opened).map_err(|_| NoticeErrorV1::Malformed)
}

fn sealing_key(notification_key_b64: &str) -> Result<LessSafeKey, NoticeErrorV1> {
    let key = notification_key(notification_key_b64).ok_or(NoticeErrorV1::BadKey)?;
    Ok(LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &key).map_err(|_| NoticeErrorV1::BadKey)?))
}

/// What a Host posts to `<relay>/v1/send`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RelaySendV1 {
    pub send_capability: String,
    /// The platform replaces an earlier notification with the same id.
    pub collapse_id: String,
    pub sealed_notice: String,
}

/// What the relay answers. `gone` means the platform no longer knows the
/// token: the Host stops sending to that target.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RelayAnswerV1 {
    pub sent: bool,
    #[serde(default)]
    pub gone: bool,
}

/// The link a Companion opens at an item of a Host:
/// `maris://host/<HostRef>/item/<collapse id>`. The item is named by its
/// collapse id, so the link carries no internal identifier; the app finds
/// the attention item with that collapse id.
pub fn item_link(host_ref: &str, item_id: &str) -> String {
    format!("maris://host/{host_ref}/item/{}", collapse_id(host_ref, item_id))
}

/// A collapse id for an item: 32 hex characters, the same for the same item.
pub fn collapse_id(host_ref: &str, item_id: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"maris-companion-collapse-v1\0");
    hasher.update(host_ref.as_bytes());
    hasher.update(b"\0");
    hasher.update(item_id.as_bytes());
    hasher.finalize().to_hex()[..32].to_owned()
}

#[cfg(test)]
mod tests;
