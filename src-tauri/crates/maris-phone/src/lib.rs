//! The phone's side of the Companion (docs/research/mobile-product-definition.md
//! §7.3–7.6): what the iOS and Android shells share.
//!
//! - **Keys** (`keys`): the phone's device identity, which signs the
//!   Bridge's pairing and reconnect proofs, its carrier key, and the HostRef
//!   derived from them; the `CompanionKey` the shell supplies, which on a
//!   phone is a hardware key behind Face ID or a fingerprint.
//! - **The link** (`link`): one stream to a Host, proved by the pairing
//!   code or the pinned key, carrying calls and the Host's events.
//! - **The app session** (`session`): enroll, open the session, sign each
//!   request, confirm with the Companion key when the Host's policy asks,
//!   and move files in bounded chunks.
//! - **The carrier** (`dial`, feature `iroh`): reaching a Host's carrier
//!   key across the internet. Everything else takes any byte stream.
//!
//! Nothing here stores anything: the shell keeps `PhoneKeysV1` in its
//! keystore and each `PairedHostV1` in its app data.

pub mod keys;
pub mod link;
pub mod session;

#[cfg(feature = "iroh")]
pub mod dial;

#[cfg(test)]
mod tests;

pub use keys::{CompanionKey, DeviceKey, PhoneKeysV1, Presence, SoftwareCompanionKey};
pub use link::{HostLink, LinkStreamV1, PairedHostV1};
pub use session::{AppSessionV1, FetchedV1};

/// What went wrong, in words the phone can show.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhoneErrorV1 {
    /// The Host answered and said no; `code` is stable, `message` is for
    /// the user.
    Refused { code: String, message: String },
    /// The link ended; reconnect and read again before acting.
    Closed,
    /// The Host did not answer in time. Whether an action happened is
    /// learned by reading, never by sending it again.
    Timeout,
    /// The carrier could not reach the Host.
    Network(String),
    /// The Host sent something this phone does not understand.
    Malformed(String),
    /// A key could not be made, read or used.
    Key(String),
    /// The user did not confirm it is them (cancelled Face ID, no
    /// passcode): `message` says why, for the user.
    Presence(String),
}

impl PhoneErrorV1 {
    pub fn code(&self) -> &str {
        match self {
            Self::Refused { code, .. } => code,
            Self::Closed => "phone_link_closed",
            Self::Timeout => "phone_link_timeout",
            Self::Network(_) => "phone_network",
            Self::Malformed(_) => "phone_malformed",
            Self::Key(_) => "phone_key",
            Self::Presence(_) => "phone_presence",
        }
    }
}

impl std::fmt::Display for PhoneErrorV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { message, .. } => formatter.write_str(message),
            Self::Closed => formatter.write_str("The connection to the computer ended."),
            Self::Timeout => formatter.write_str("The computer did not answer in time."),
            Self::Network(message) => write!(formatter, "The computer could not be reached: {message}"),
            Self::Malformed(message) => write!(formatter, "The computer sent something this phone does not understand: {message}"),
            Self::Key(message) => write!(formatter, "This phone's key could not be used: {message}"),
            Self::Presence(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PhoneErrorV1 {}

impl From<maris_companion::link::LinkRefusalV1> for PhoneErrorV1 {
    fn from(refusal: maris_companion::link::LinkRefusalV1) -> Self {
        Self::Refused { code: refusal.code, message: refusal.message }
    }
}

pub type Result<T> = std::result::Result<T, PhoneErrorV1>;

/// Seconds since the epoch, as the Host counts them.
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

/// A fresh identifier: `prefix-` and 32 hex characters.
pub(crate) fn random_id(prefix: &str) -> String {
    let mut bytes = [0u8; 16];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes).expect("the system's randomness");
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{prefix}-{hex}")
}
