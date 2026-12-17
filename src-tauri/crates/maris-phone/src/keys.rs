//! The phone's keys.
//!
//! - **Device identity** (Ed25519): signs the Bridge's pairing and
//!   reconnect transcripts, so a Host pins this phone as it pins any device.
//! - **Carrier key** (Ed25519 seed): the phone's iroh endpoint key. A Host
//!   admits it only while a pairing window is open or once it is paired.
//! - **HostRef**: derived from a random device id, exactly as a desktop
//!   derives its own, so a Host names the phone as it names any device.
//! - **Companion key** (P-256): proves the user is present, for enrollment,
//!   each app session and each step-up. On a phone it is a hardware key
//!   behind Face ID or a fingerprint that never leaves it; the shell
//!   supplies it through `CompanionKey`. `SoftwareCompanionKey` stands in
//!   for it in tests and in the simulator, and says so.
//!
//! `PhoneKeysV1` is the secret the shell keeps in its keystore.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::{
    rand::{SecureRandom, SystemRandom},
    signature::{EcdsaKeyPair, Ed25519KeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING},
};
use serde::{Deserialize, Serialize};

use maris_companion::CompanionPublicKey;
use maris_link::transcript::TranscriptSigner;

use crate::{PhoneErrorV1, Result};

const KEYS_SCHEMA: &str = "maris-phone-keys-v1";
const HOST_REF_PREFIX: &str = "host:v1:";

/// The phone's long-lived secrets: what the shell stores, sealed by the
/// platform keystore. `Debug` shows none of it.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhoneKeysV1 {
    schema: String,
    device_id: String,
    device_seed: String,
    carrier_seed: String,
}

impl std::fmt::Debug for PhoneKeysV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PhoneKeysV1").field("host_ref", &self.host_ref()).finish_non_exhaustive()
    }
}

fn seed() -> Result<[u8; 32]> {
    let mut bytes = [0u8; 32];
    SystemRandom::new().fill(&mut bytes).map_err(|_| PhoneErrorV1::Key("no randomness".into()))?;
    Ok(bytes)
}

fn seed_of(text: &str) -> Result<[u8; 32]> {
    STANDARD
        .decode(text)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| PhoneErrorV1::Key("the stored keys are unreadable".into()))
}

impl PhoneKeysV1 {
    /// New keys for a phone that has none.
    pub fn generate() -> Result<Self> {
        Ok(Self {
            schema: KEYS_SCHEMA.into(),
            device_id: crate::random_id("phone"),
            device_seed: STANDARD.encode(seed()?),
            carrier_seed: STANDARD.encode(seed()?),
        })
    }

    /// Keys the shell stored, checked.
    pub fn from_stored(text: &str) -> Result<Self> {
        let keys: Self = serde_json::from_str(text).map_err(|_| PhoneErrorV1::Key("the stored keys are unreadable".into()))?;
        if keys.schema != KEYS_SCHEMA || keys.device_id.is_empty() {
            return Err(PhoneErrorV1::Key("the stored keys are of another version".into()));
        }
        seed_of(&keys.device_seed)?;
        seed_of(&keys.carrier_seed)?;
        Ok(keys)
    }

    /// What the shell stores.
    pub fn to_stored(&self) -> String {
        serde_json::to_string(self).expect("plain strings")
    }

    /// This phone's HostRef, as every Host names it.
    pub fn host_ref(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"pastey-host-ref-v1\0");
        hasher.update(self.device_id.as_bytes());
        format!("{HOST_REF_PREFIX}{}", hasher.finalize().to_hex())
    }

    /// The device identity key.
    pub fn device(&self) -> DeviceKey {
        let seed = seed_of(&self.device_seed).expect("checked when made or read");
        DeviceKey(Ed25519KeyPair::from_seed_unchecked(&seed).expect("any 32 bytes are a seed"))
    }

    /// The carrier key's seed, for the carrier this phone dials with.
    pub fn carrier_seed(&self) -> [u8; 32] {
        seed_of(&self.carrier_seed).expect("checked when made or read")
    }
}

/// The phone's device identity: signs Bridge transcripts.
pub struct DeviceKey(Ed25519KeyPair);

impl DeviceKey {
    pub fn public_key(&self) -> [u8; 32] {
        self.0.public_key().as_ref().try_into().expect("an Ed25519 public key is 32 bytes")
    }
}

impl TranscriptSigner for DeviceKey {
    fn public_key(&self) -> [u8; 32] {
        DeviceKey::public_key(self)
    }

    fn sign_bridge_transcript(&self, purpose: &str, digest: &[u8; 32]) -> [u8; 64] {
        maris_link::transcript::sign_bridge_transcript(&self.0, purpose, digest)
    }
}

/// Why the Companion key signs. On a phone each is a user-presence prompt
/// (Face ID, Touch ID or the passcode), asked as §7.2 says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// Asking a Host to make this phone its Companion. The app asks before
    /// it pairs (a pairing code is good once), as the app session's
    /// presence, which the enrollment's signature then uses.
    Enroll,
    /// Opening the app session: asked once, and that presence opens the
    /// session with each Host until the app locks.
    Session,
    /// Confirming one action the Host's policy names: asked each time.
    StepUp,
}

impl Presence {
    /// Whether the user is asked again even within an open app session.
    pub fn fresh(self) -> bool {
        self == Self::StepUp
    }

    /// What the system prompt says.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Enroll => "Make this phone a Companion of your computer",
            Self::Session => "Unlock your computers in Maris",
            Self::StepUp => "Confirm this action",
        }
    }
}

/// The key that proves the user is there: P-256, ECDSA with SHA-256, DER
/// signatures. On a phone, `sign` asks for Face ID or the passcode as
/// `presence` says, and fails if the user declines.
pub trait CompanionKey: Send + Sync {
    /// X9.63 uncompressed (65 bytes).
    fn public_key(&self) -> Vec<u8>;
    fn sign(&self, message: &[u8], presence: Presence) -> Result<Vec<u8>>;

    /// What the Host shows when it asks its user to grant this phone, so
    /// they can compare it with the phone's screen.
    fn fingerprint(&self) -> Result<String> {
        CompanionPublicKey::from_x963(&self.public_key())
            .map(|key| key.fingerprint())
            .map_err(|_| PhoneErrorV1::Key("not a P-256 key".into()))
    }
}

/// A Companion key held in memory. For tests and the simulator only: it
/// asks for no one's presence, and anything that reads the phone's storage
/// can use it.
pub struct SoftwareCompanionKey {
    pkcs8: Vec<u8>,
    pair: EcdsaKeyPair,
}

impl SoftwareCompanionKey {
    pub fn generate() -> Result<Self> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
            .map_err(|_| PhoneErrorV1::Key("no P-256 key".into()))?;
        Self::from_pkcs8(pkcs8.as_ref())
    }

    pub fn from_pkcs8(pkcs8: &[u8]) -> Result<Self> {
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8, &SystemRandom::new())
            .map_err(|_| PhoneErrorV1::Key("the stored Companion key is unreadable".into()))?;
        Ok(Self { pkcs8: pkcs8.to_vec(), pair })
    }

    pub fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }
}

impl CompanionKey for SoftwareCompanionKey {
    fn public_key(&self) -> Vec<u8> {
        self.pair.public_key().as_ref().to_vec()
    }

    fn sign(&self, message: &[u8], _presence: Presence) -> Result<Vec<u8>> {
        self.pair
            .sign(&SystemRandom::new(), message)
            .map(|signature| signature.as_ref().to_vec())
            .map_err(|_| PhoneErrorV1::Key("signing failed".into()))
    }
}
