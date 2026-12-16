//! The Companion protocol ([mobile product definition §7]).
//!
//! A phone is the **Companion** of a Host: the Host's own user, present
//! through another device, under a grant only that Host's user can give. This
//! crate holds what the phone and the Host must agree on, and nothing about
//! how bytes travel, so any carrier can move it:
//!
//! - **The Companion key.** A P-256 key the phone keeps in hardware (Secure
//!   Enclave, StrongBox) and can use only after the user authenticated. Its
//!   public key is registered in the grant (`CompanionPublicKey`).
//! - **The app session.** When the user authenticates (Face ID or the
//!   platform's equivalent), the phone makes a short-lived Ed25519 session
//!   key in memory, and the Companion key certifies it once
//!   (`SessionCertificateV1`). The phone proves the session key to each Host
//!   on each link session (`SessionProofV1`). One authentication, then no
//!   prompt for ordinary use.
//! - **Request authentication.** Every request is signed by the session key,
//!   bound to the link session it travels on, its attempt id, the state
//!   version it was taken against and the exact command (`CompanionRequestV1`).
//! - **Step-up.** An action the grant's policy names carries a fresh
//!   Companion-key signature over that exact action and a one-shot Host
//!   nonce (`StepUpV1`), so the user authenticates again for it.
//! - **The allow-list.** `CompanionCommandV1` is the only thing a Companion
//!   can ask; each command has a class (`CommandClassV1`) the policy reads.
//!
//! Lifetimes are kept apart on purpose. A credential (the session
//! certificate, a step-up signature) proves who is acting and for how long;
//! it never extends or shortens how long a decision may stay pending on the
//! Host, which the Host's own state decides. The Host revalidates that state,
//! and its grant, when it executes.
//!
//! Verification is pure. Callers pass the time, the registered keys, the
//! link's session pair and the nonce they issued; the crate keeps no state.
//! Remembering attempt ids and spending nonces are the Host's.
//!
//! [mobile product definition §7]: ../../../../docs/research/mobile-product-definition.md

pub mod link;
pub mod push;

use base64::{engine::general_purpose::STANDARD, Engine};
use ring::{
    rand::SystemRandom,
    signature::{
        Ed25519KeyPair, KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_ASN1, ED25519,
    },
};
use serde::{Deserialize, Serialize};

pub const SESSION_SCHEMA: &str = "maris-companion-session-v1";

const ENROLLMENT_DOMAIN: &[u8] = b"maris-companion-enrollment-v1\0";
const CERTIFICATE_DOMAIN: &[u8] = b"maris-companion-certificate-v1\0";
const PROOF_DOMAIN: &[u8] = b"maris-companion-session-proof-v1\0";
const REQUEST_DOMAIN: &[u8] = b"maris-companion-request-v1\0";
const STEP_UP_DOMAIN: &[u8] = b"maris-companion-step-up-v1\0";
const COMMAND_DOMAIN: &[u8] = b"maris-companion-command-v1\0";
const FINGERPRINT_DOMAIN: &[u8] = b"maris-companion-key-v1\0";

/// The longest an app session may last, whatever its certificate says. The
/// Host enforces it; the phone ends sessions much earlier (in the
/// background, at device lock).
pub const MAX_SESSION_SECONDS: i64 = 12 * 60 * 60;
/// How old a step-up signature may be when it arrives.
pub const STEP_UP_MAX_AGE_SECONDS: i64 = 60;
/// Tolerated difference between the phone's clock and the Host's.
pub const CLOCK_SKEW_SECONDS: i64 = 120;
/// The longest text one request may carry (a turn, a shared note).
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
/// The longest opaque id (task, review, conversation, Place, nonce).
pub const MAX_ID_BYTES: usize = 160;

/// Why a Companion message was refused. Stable codes for both sides.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionErrorV1 {
    MalformedKey,
    MalformedSignature,
    CertificateInvalid,
    CertificateExpired,
    SessionProofInvalid,
    SessionExpired,
    RequestSignatureInvalid,
    StepUpRequired,
    StepUpInvalid,
    StepUpExpired,
    EnrollmentInvalid,
    InvalidInput,
}

impl CompanionErrorV1 {
    pub fn code(self) -> &'static str {
        match self {
            Self::MalformedKey => "companion_malformed_key",
            Self::MalformedSignature => "companion_malformed_signature",
            Self::CertificateInvalid => "companion_certificate_invalid",
            Self::CertificateExpired => "companion_certificate_expired",
            Self::SessionProofInvalid => "companion_session_proof_invalid",
            Self::SessionExpired => "companion_session_expired",
            Self::RequestSignatureInvalid => "companion_request_signature_invalid",
            Self::StepUpRequired => "companion_step_up_required",
            Self::StepUpInvalid => "companion_step_up_invalid",
            Self::StepUpExpired => "companion_step_up_expired",
            Self::EnrollmentInvalid => "companion_enrollment_invalid",
            Self::InvalidInput => "companion_invalid_input",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::MalformedKey => "The phone's key is not a valid key.",
            Self::MalformedSignature => "The phone's signature is not readable.",
            Self::CertificateInvalid => "The phone's app session was not signed by its registered key.",
            Self::CertificateExpired => "The phone's app session has ended. Unlock the app again.",
            Self::SessionProofInvalid => "The phone could not prove its app session on this connection.",
            Self::SessionExpired => "The phone's app session has ended. Unlock the app again.",
            Self::RequestSignatureInvalid => "The request was not signed by the phone's app session.",
            Self::StepUpRequired => "This action needs you to confirm it on the phone.",
            Self::StepUpInvalid => "The confirmation does not match this action.",
            Self::StepUpExpired => "The confirmation is too old. Confirm the action again.",
            Self::EnrollmentInvalid => "The phone could not prove it holds the key it registered.",
            Self::InvalidInput => "The request is not valid.",
        }
    }
}

impl std::fmt::Display for CompanionErrorV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message())
    }
}

impl std::error::Error for CompanionErrorV1 {}

type Result<T> = std::result::Result<T, CompanionErrorV1>;

/// Length-prefixed fields after a domain separator, so no two different
/// field lists sign the same bytes.
fn transcript(domain: &[u8], fields: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(domain.len() + fields.iter().map(|field| 4 + field.len()).sum::<usize>());
    out.extend_from_slice(domain);
    for field in fields {
        out.extend_from_slice(&(field.len() as u32).to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

fn decode_fixed<const N: usize>(text: &str, error: CompanionErrorV1) -> Result<[u8; N]> {
    let bytes = STANDARD.decode(text).map_err(|_| error)?;
    bytes.try_into().map_err(|_| error)
}

fn decode_signature(text: &str) -> Result<Vec<u8>> {
    let bytes = STANDARD
        .decode(text)
        .map_err(|_| CompanionErrorV1::MalformedSignature)?;
    // A DER ECDSA P-256 signature is at most 72 bytes; Ed25519 is 64.
    if bytes.is_empty() || bytes.len() > 72 {
        return Err(CompanionErrorV1::MalformedSignature);
    }
    Ok(bytes)
}

pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// An opaque id: non-empty, bounded, printable ASCII without spaces.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_BYTES && id.bytes().all(|byte| byte.is_ascii_graphic())
}

fn valid_text(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= MAX_TEXT_BYTES
}

/// The phone's Companion key: P-256, X9.63 uncompressed (65 bytes), the form
/// CryptoKit's `x963Representation` and an Android `ECPublicKey` encode to.
/// Signatures are ECDSA with SHA-256, DER-encoded (CryptoKit
/// `derRepresentation`, Android `SHA256withECDSA`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompanionPublicKey([u8; 65]);

impl CompanionPublicKey {
    pub fn from_x963(bytes: &[u8]) -> Result<Self> {
        let key: [u8; 65] = bytes.try_into().map_err(|_| CompanionErrorV1::MalformedKey)?;
        if key[0] != 0x04 {
            return Err(CompanionErrorV1::MalformedKey);
        }
        Ok(Self(key))
    }

    pub fn from_base64(text: &str) -> Result<Self> {
        Self::from_x963(&decode_fixed::<65>(text, CompanionErrorV1::MalformedKey)?)
    }

    pub fn to_base64(&self) -> String {
        encode(&self.0)
    }

    pub fn as_bytes(&self) -> &[u8; 65] {
        &self.0
    }

    /// A short form to compare on the phone and at the Host before granting.
    pub fn fingerprint(&self) -> String {
        let digest = blake3::hash(&transcript(FINGERPRINT_DOMAIN, &[&self.0]));
        let hex: String = digest.as_bytes()[..10].iter().map(|byte| format!("{byte:02x}")).collect();
        hex.as_bytes()
            .chunks(4)
            .map(|chunk| std::str::from_utf8(chunk).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("-")
    }

    /// Verifies a DER ECDSA P-256 SHA-256 signature. An invalid point fails
    /// here like a wrong signature.
    pub fn verify(&self, message: &[u8], signature_der: &[u8]) -> Result<()> {
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &self.0)
            .verify(message, signature_der)
            .map_err(|_| CompanionErrorV1::CertificateInvalid)
    }
}

// ---------------------------------------------------------------------------
// Enrollment: the phone proves at grant time that it holds the key it
// registers, on the link session it is pairing over.

/// What the Companion key signs when the phone asks to be granted.
pub fn enrollment_message(host_ref: &str, phone_device_key: &[u8; 32], session_pair: &str, host_nonce: &str) -> Vec<u8> {
    transcript(
        ENROLLMENT_DOMAIN,
        &[host_ref.as_bytes(), phone_device_key, session_pair.as_bytes(), host_nonce.as_bytes()],
    )
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnrollmentV1 {
    /// The Companion key, base64 X9.63.
    pub companion_key: String,
    /// A key for encrypting notifications to the phone, base64 (32 bytes).
    /// The Host uses it only to seal push payloads.
    pub notification_key: String,
    /// The phone's name as its user set it, for display only.
    pub label: String,
    /// DER signature by the Companion key over `enrollment_message`.
    pub signature: String,
}

pub struct VerifiedEnrollmentV1 {
    pub companion_key: CompanionPublicKey,
    pub notification_key: [u8; 32],
    pub label: String,
}

pub fn verify_enrollment(
    enrollment: &EnrollmentV1,
    host_ref: &str,
    phone_device_key: &[u8; 32],
    session_pair: &str,
    host_nonce: &str,
) -> Result<VerifiedEnrollmentV1> {
    let companion_key = CompanionPublicKey::from_base64(&enrollment.companion_key)?;
    let notification_key = decode_fixed::<32>(&enrollment.notification_key, CompanionErrorV1::MalformedKey)?;
    let signature = decode_signature(&enrollment.signature)?;
    companion_key
        .verify(&enrollment_message(host_ref, phone_device_key, session_pair, host_nonce), &signature)
        .map_err(|_| CompanionErrorV1::EnrollmentInvalid)?;
    let label = enrollment.label.trim();
    let label = if label.is_empty() || label.chars().count() > 64 || label.chars().any(char::is_control) {
        "Phone".to_owned()
    } else {
        label.to_owned()
    };
    Ok(VerifiedEnrollmentV1 { companion_key, notification_key, label })
}

// ---------------------------------------------------------------------------
// The app session.

/// What the Companion key signs once per app session. It names no Host: one
/// authentication opens the session on every Host where this key is a
/// registered Companion. It is useless without the session key it names.
pub fn certificate_message(phone_device_key: &[u8; 32], session_key: &[u8; 32], issued_at: i64, not_after: i64) -> Vec<u8> {
    transcript(
        CERTIFICATE_DOMAIN,
        &[
            SESSION_SCHEMA.as_bytes(),
            phone_device_key,
            session_key,
            &issued_at.to_be_bytes(),
            &not_after.to_be_bytes(),
        ],
    )
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionCertificateV1 {
    pub schema: String,
    /// The phone's Ed25519 device identity, base64.
    pub phone_device_key: String,
    /// The app session's Ed25519 key, base64.
    pub session_key: String,
    pub issued_at: i64,
    pub not_after: i64,
    /// DER signature by the Companion key over `certificate_message`.
    pub signature: String,
}

impl SessionCertificateV1 {
    pub fn digest(&self) -> [u8; 32] {
        let phone = STANDARD.decode(&self.phone_device_key).unwrap_or_default();
        let session = STANDARD.decode(&self.session_key).unwrap_or_default();
        let signature = STANDARD.decode(&self.signature).unwrap_or_default();
        *blake3::hash(&transcript(
            CERTIFICATE_DOMAIN,
            &[
                self.schema.as_bytes(),
                &phone,
                &session,
                &self.issued_at.to_be_bytes(),
                &self.not_after.to_be_bytes(),
                &signature,
            ],
        ))
        .as_bytes()
    }
}

/// What the session key signs to open the app session on one link session.
pub fn session_proof_message(certificate_digest: &[u8; 32], host_ref: &str, session_pair: &str, host_nonce: &str) -> Vec<u8> {
    transcript(
        PROOF_DOMAIN,
        &[certificate_digest, host_ref.as_bytes(), session_pair.as_bytes(), host_nonce.as_bytes()],
    )
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionProofV1 {
    pub certificate: SessionCertificateV1,
    /// The nonce this Host issued on this link session.
    pub host_nonce: String,
    /// Ed25519 signature by the session key over `session_proof_message`.
    pub signature: String,
}

/// What the Host checks an app session against.
pub struct SessionContext<'a> {
    /// The Companion key registered in the grant.
    pub companion_key: &'a CompanionPublicKey,
    /// The phone's device key, as proven on the link session.
    pub phone_device_key: &'a [u8; 32],
    /// This Host.
    pub host_ref: &'a str,
    /// The link session the proof arrived on.
    pub session_pair: &'a str,
    /// The nonce this Host issued on that link session.
    pub host_nonce: &'a str,
    pub now: i64,
}

/// An app session the Host accepted, for exactly one link session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedSessionV1 {
    pub session_key: [u8; 32],
    pub certificate_digest: [u8; 32],
    /// When it ends here: the certificate's own end, never later than
    /// `MAX_SESSION_SECONDS` after it was issued.
    pub not_after: i64,
}

pub fn verify_session(proof: &SessionProofV1, context: &SessionContext<'_>) -> Result<VerifiedSessionV1> {
    let certificate = &proof.certificate;
    if certificate.schema != SESSION_SCHEMA || proof.host_nonce != context.host_nonce {
        return Err(CompanionErrorV1::SessionProofInvalid);
    }
    let phone_device_key = decode_fixed::<32>(&certificate.phone_device_key, CompanionErrorV1::CertificateInvalid)?;
    if &phone_device_key != context.phone_device_key {
        return Err(CompanionErrorV1::CertificateInvalid);
    }
    let session_key = decode_fixed::<32>(&certificate.session_key, CompanionErrorV1::CertificateInvalid)?;
    if certificate.not_after <= certificate.issued_at || certificate.issued_at > context.now + CLOCK_SKEW_SECONDS {
        return Err(CompanionErrorV1::CertificateInvalid);
    }
    let not_after = certificate.not_after.min(certificate.issued_at.saturating_add(MAX_SESSION_SECONDS));
    if not_after <= context.now {
        return Err(CompanionErrorV1::CertificateExpired);
    }
    let signature = decode_signature(&certificate.signature)?;
    context.companion_key.verify(
        &certificate_message(&phone_device_key, &session_key, certificate.issued_at, certificate.not_after),
        &signature,
    )?;
    let certificate_digest = certificate.digest();
    let proof_signature = decode_signature(&proof.signature)?;
    UnparsedPublicKey::new(&ED25519, &session_key)
        .verify(
            &session_proof_message(&certificate_digest, context.host_ref, context.session_pair, context.host_nonce),
            &proof_signature,
        )
        .map_err(|_| CompanionErrorV1::SessionProofInvalid)?;
    Ok(VerifiedSessionV1 { session_key, certificate_digest, not_after })
}

/// The phone's in-memory app-session key. Dropping it ends the session on
/// the phone's side.
pub struct SessionKeyPair(Ed25519KeyPair);

impl SessionKeyPair {
    pub fn generate() -> Result<Self> {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|_| CompanionErrorV1::MalformedKey)?;
        Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
            .map(Self)
            .map_err(|_| CompanionErrorV1::MalformedKey)
    }

    pub fn public_key(&self) -> [u8; 32] {
        let mut key = [0u8; 32];
        key.copy_from_slice(self.0.public_key().as_ref());
        key
    }

    pub fn prove(&self, certificate: SessionCertificateV1, host_ref: &str, session_pair: &str, host_nonce: &str) -> SessionProofV1 {
        let signature = self.0.sign(&session_proof_message(&certificate.digest(), host_ref, session_pair, host_nonce));
        SessionProofV1 {
            certificate,
            host_nonce: host_nonce.to_owned(),
            signature: encode(signature.as_ref()),
        }
    }

    /// Signs one request for one link session.
    pub fn sign_request(
        &self,
        session_pair: &str,
        attempt_id: &str,
        state_version: Option<&str>,
        command: CompanionCommandV1,
        step_up: Option<StepUpV1>,
    ) -> CompanionRequestV1 {
        let message = request_message(session_pair, attempt_id, state_version, &command_digest(&command), step_up.as_ref());
        CompanionRequestV1 {
            attempt_id: attempt_id.to_owned(),
            state_version: state_version.map(str::to_owned),
            command,
            step_up,
            signature: encode(self.0.sign(&message).as_ref()),
        }
    }
}

// ---------------------------------------------------------------------------
// The allow-list.

/// How a command may change things, which the grant's step-up policy reads.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandClassV1 {
    /// Reads what the Host shows its user. Never needs step-up.
    See,
    /// Text, images and files between the phone and this Host.
    Share,
    /// Answers a native approval.
    Decide,
    /// Keeps the user's own work moving on this Host.
    Act,
    /// Sends a folder to another machine, or admits another device's work.
    Direct,
}

/// Where work happens, as the phone names it, never by path: a Place of
/// this Host, or a folder a device of one of its Bridges shares with it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlaceRefV1 {
    Here { place_id: String },
    Shared { bridge_id: String, host_ref: String, scope_ref: String },
}

impl PlaceRefV1 {
    fn valid(&self) -> bool {
        match self {
            Self::Here { place_id } => valid_id(place_id),
            Self::Shared { bridge_id, host_ref, scope_ref } => {
                [bridge_id, host_ref, scope_ref].iter().all(|id| valid_id(id))
            }
        }
    }
}

/// A session, as the phone names it: its place, its Agent and the Agent's
/// own id.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionRefV1 {
    pub place: PlaceRefV1,
    pub agent: String,
    pub session_id: String,
}

impl SessionRefV1 {
    fn valid(&self) -> bool {
        self.place.valid() && valid_id(&self.agent) && valid_id(&self.session_id)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeDecisionV1 {
    ApproveOnce,
    Deny,
}

/// The only things a Companion can ask a Host. Each maps to one existing
/// local-user command on the Host (or a read the Host's own UI makes); a Host
/// adds none, and names no path: a Place is the Host's own id.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", content = "args", rename_all = "snake_case", deny_unknown_fields)]
pub enum CompanionCommandV1 {
    // See.
    Attention,
    HostStatus,
    /// The folders this Host's user works in, by the Host's own ids.
    ListPlaces,
    /// The Agents' sessions (the conversations) in one Place, or in all.
    ListSessions { place_id: Option<String> },
    /// What one device of a Bridge shares with this Host, and the sessions
    /// there this Host may see, as that device answers.
    SharedWith { bridge_id: String, host_ref: String },
    /// One session as the desk shows it: its recent history, and here its
    /// Sources and lineage.
    SessionHistory { session: SessionRefV1 },
    TaskStatus { task_id: String },
    /// The sessions one conversation may read, and the session it
    /// continues. A conversation is named by the id its view made for it.
    ConversationSources { conversation_id: String },
    ListMovements,
    DevicesAndPermissions,
    HostConfiguration,
    ListShared,
    FetchShared { item_id: String },
    // Share.
    ShareText { text: String, copy_to_clipboard: bool },
    /// Announces a file the phone will send; its bytes follow on the
    /// carrier's transfer path, checked against `blake3`.
    ShareFile { name: String, mime_type: String, size: u64, blake3: String, copy_to_clipboard: bool },
    // Decide.
    DecideNative { task_id: String, review_ref: String, content_digest: String, decision: NativeDecisionV1 },
    // Act.
    Stop { task_id: String },
    /// Asks the device a task of this Host's Bridge ran on what became of
    /// it (a query: nothing is resumed).
    Reconcile { bridge_id: String, task_id: String },
    /// Delivers a movement's durable result again (the Agent is not run).
    RetryReturn { bridge_id: String, movement_id: String },
    /// The next turn of this Host's user's conversation with `agent` in a
    /// place, as the desk's composer sends it; `conversation_id` names the
    /// conversation whose Sources ride on it. On another device, that
    /// device's own Review or Full Access admits it.
    SendTurn {
        place: PlaceRefV1,
        agent: String,
        text: String,
        model: Option<String>,
        effort: Option<String>,
        conversation_id: Option<String>,
    },
    /// The first turn of a new conversation with `agent` in a place.
    NewConversation {
        place: PlaceRefV1,
        agent: String,
        text: String,
        model: Option<String>,
        effort: Option<String>,
        conversation_id: Option<String>,
    },
    /// A turn in an existing session, only while it still ends where the
    /// phone saw it (the state version).
    ContinueSession { session: SessionRefV1, text: String, model: Option<String>, effort: Option<String> },
    AttachSource { conversation_id: String, source: SessionRefV1 },
    /// Detaches one Source (`S1`, …), or all of them.
    DetachSource { conversation_id: String, source_id: Option<String> },
    /// Continue with…: the new conversation `conversation_id` with `agent`
    /// in a place continues `source`. Its first turn is a NewConversation.
    ContinueWith { conversation_id: String, agent: String, place: PlaceRefV1, source: SessionRefV1 },
    DenyRequest { review_id: String },
    /// The phone gives up its own grant here; it can only take authority
    /// away, so it names no state version.
    GiveUpGrant,
    /// Turns this Host's notifications to the phone on (with where and how
    /// to reach it) or off. It names no state version.
    SetPush { push: Option<push::PushTargetV1> },
    // Direct.
    AcceptRequest { review_id: String },
    /// Proposes sending a Place's folder to a device of a Bridge for Codex
    /// to run `task` there; nothing moves until ApproveMovement.
    ProposeMovement {
        place_id: String,
        bridge_id: String,
        target_host_ref: String,
        task: String,
        conversation_id: Option<String>,
    },
    ApproveMovement { bridge_id: String, movement_id: String },
}

impl CompanionCommandV1 {
    pub fn class(&self) -> CommandClassV1 {
        use CompanionCommandV1::*;
        match self {
            Attention | HostStatus | ListPlaces | ListSessions { .. } | SharedWith { .. } | SessionHistory { .. } | TaskStatus { .. }
            | ConversationSources { .. } | ListMovements | DevicesAndPermissions
            | HostConfiguration | ListShared | FetchShared { .. } => CommandClassV1::See,
            ShareText { .. } | ShareFile { .. } => CommandClassV1::Share,
            DecideNative { .. } => CommandClassV1::Decide,
            Stop { .. } | Reconcile { .. } | RetryReturn { .. } | SendTurn { .. } | NewConversation { .. }
            | ContinueSession { .. } | AttachSource { .. } | DetachSource { .. } | ContinueWith { .. }
            | DenyRequest { .. } | GiveUpGrant | SetPush { .. } => CommandClassV1::Act,
            AcceptRequest { .. } | ProposeMovement { .. } | ApproveMovement { .. } => CommandClassV1::Direct,
        }
    }

    /// The wire name, as signed in a step-up.
    pub fn name(&self) -> &'static str {
        use CompanionCommandV1::*;
        match self {
            Attention => "attention",
            HostStatus => "host_status",
            ListPlaces => "list_places",
            ListSessions { .. } => "list_sessions",
            SharedWith { .. } => "shared_with",
            SessionHistory { .. } => "session_history",
            TaskStatus { .. } => "task_status",
            ConversationSources { .. } => "conversation_sources",
            ListMovements => "list_movements",
            DevicesAndPermissions => "devices_and_permissions",
            HostConfiguration => "host_configuration",
            ListShared => "list_shared",
            FetchShared { .. } => "fetch_shared",
            ShareText { .. } => "share_text",
            ShareFile { .. } => "share_file",
            DecideNative { .. } => "decide_native",
            Stop { .. } => "stop",
            Reconcile { .. } => "reconcile",
            RetryReturn { .. } => "retry_return",
            SendTurn { .. } => "send_turn",
            NewConversation { .. } => "new_conversation",
            ContinueSession { .. } => "continue_session",
            AttachSource { .. } => "attach_source",
            DetachSource { .. } => "detach_source",
            ContinueWith { .. } => "continue_with",
            DenyRequest { .. } => "deny_request",
            GiveUpGrant => "give_up_grant",
            SetPush { .. } => "set_push",
            AcceptRequest { .. } => "accept_request",
            ProposeMovement { .. } => "propose_movement",
            ApproveMovement { .. } => "approve_movement",
        }
    }

    /// Bounds every field before the Host looks further.
    pub fn validate(&self) -> Result<()> {
        use CompanionCommandV1::*;
        let ids_ok = |ids: &[&str]| ids.iter().all(|id| valid_id(id));
        let option_ok = |value: &Option<String>| value.as_deref().is_none_or(valid_id);
        let ok = match self {
            Attention | HostStatus | ListPlaces | ListMovements | DevicesAndPermissions | HostConfiguration
            | ListShared | GiveUpGrant => true,
            SetPush { push } => push.as_ref().is_none_or(push::PushTargetV1::valid),
            ListSessions { place_id } => option_ok(place_id),
            SharedWith { bridge_id, host_ref } => ids_ok(&[bridge_id, host_ref]),
            SessionHistory { session } => session.valid(),
            TaskStatus { task_id } | Stop { task_id } => valid_id(task_id),
            Reconcile { bridge_id, task_id } => ids_ok(&[bridge_id, task_id]),
            ConversationSources { conversation_id } => valid_id(conversation_id),
            FetchShared { item_id } => valid_id(item_id),
            ShareText { text, .. } => valid_text(text),
            ShareFile { name, mime_type, blake3, .. } => {
                let name_ok = !name.trim().is_empty()
                    && name.chars().count() <= 255
                    && !name.chars().any(|character| character.is_control() || character == '/' || character == '\\');
                name_ok && valid_id(mime_type) && blake3.len() == 64 && blake3.bytes().all(|byte| byte.is_ascii_hexdigit())
            }
            DecideNative { task_id, review_ref, content_digest, .. } => ids_ok(&[task_id, review_ref, content_digest]),
            RetryReturn { bridge_id, movement_id } | ApproveMovement { bridge_id, movement_id } => {
                ids_ok(&[bridge_id, movement_id])
            }
            SendTurn { place, agent, text, model, effort, conversation_id }
            | NewConversation { place, agent, text, model, effort, conversation_id } => {
                place.valid() && valid_id(agent) && valid_text(text) && option_ok(model) && option_ok(effort) && option_ok(conversation_id)
            }
            ContinueSession { session, text, model, effort } => {
                session.valid() && valid_text(text) && option_ok(model) && option_ok(effort)
            }
            AttachSource { conversation_id, source } => valid_id(conversation_id) && source.valid(),
            DetachSource { conversation_id, source_id } => valid_id(conversation_id) && option_ok(source_id),
            ContinueWith { conversation_id, agent, place, source } => {
                ids_ok(&[conversation_id, agent]) && place.valid() && source.valid()
            }
            DenyRequest { review_id } | AcceptRequest { review_id } => valid_id(review_id),
            ProposeMovement { place_id, bridge_id, target_host_ref, task, conversation_id } => {
                ids_ok(&[place_id, bridge_id, target_host_ref]) && valid_text(task) && option_ok(conversation_id)
            }
        };
        if ok {
            Ok(())
        } else {
            Err(CompanionErrorV1::InvalidInput)
        }
    }
}

/// The exact command, as both sides hash it.
pub fn command_digest(command: &CompanionCommandV1) -> [u8; 32] {
    let body = serde_json::to_vec(command).unwrap_or_default();
    *blake3::hash(&transcript(COMMAND_DOMAIN, &[&body])).as_bytes()
}

/// Which classes need step-up, chosen by the Host's user in the grant.
/// Additional confirmation is configurable, never mandatory for routine
/// use: by default only Direct (a folder leaving this Host, another
/// device's work admitted here) asks for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StepUpPolicyV1 {
    pub share: bool,
    pub decide: bool,
    pub act: bool,
    pub direct: bool,
}

impl Default for StepUpPolicyV1 {
    fn default() -> Self {
        Self { share: false, decide: false, act: false, direct: true }
    }
}

impl StepUpPolicyV1 {
    pub fn requires(&self, class: CommandClassV1) -> bool {
        match class {
            CommandClassV1::See => false,
            CommandClassV1::Share => self.share,
            CommandClassV1::Decide => self.decide,
            CommandClassV1::Act => self.act,
            CommandClassV1::Direct => self.direct,
        }
    }
}

// ---------------------------------------------------------------------------
// Step-up.

/// What the Companion key signs, with a fresh user authentication, for one
/// exact action.
#[allow(clippy::too_many_arguments)]
pub fn step_up_message(
    grant_id: &str,
    host_ref: &str,
    session_pair: &str,
    command: &CompanionCommandV1,
    state_version: Option<&str>,
    host_nonce: &str,
    signed_at: i64,
) -> Vec<u8> {
    transcript(
        STEP_UP_DOMAIN,
        &[
            grant_id.as_bytes(),
            host_ref.as_bytes(),
            session_pair.as_bytes(),
            command.name().as_bytes(),
            &command_digest(command),
            state_version.unwrap_or_default().as_bytes(),
            host_nonce.as_bytes(),
            &signed_at.to_be_bytes(),
        ],
    )
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StepUpV1 {
    /// A one-shot nonce this Host issued for step-up.
    pub host_nonce: String,
    pub signed_at: i64,
    /// DER signature by the Companion key over `step_up_message`.
    pub signature: String,
}

pub struct StepUpContext<'a> {
    pub companion_key: &'a CompanionPublicKey,
    pub grant_id: &'a str,
    pub host_ref: &'a str,
    pub session_pair: &'a str,
    pub now: i64,
}

/// Checks a step-up's signature and age. The caller checks, and spends,
/// its nonce.
pub fn verify_step_up(
    step_up: &StepUpV1,
    command: &CompanionCommandV1,
    state_version: Option<&str>,
    context: &StepUpContext<'_>,
) -> Result<()> {
    if !valid_id(&step_up.host_nonce) {
        return Err(CompanionErrorV1::StepUpInvalid);
    }
    if step_up.signed_at > context.now + CLOCK_SKEW_SECONDS
        || step_up.signed_at < context.now - STEP_UP_MAX_AGE_SECONDS - CLOCK_SKEW_SECONDS
    {
        return Err(CompanionErrorV1::StepUpExpired);
    }
    let signature = decode_signature(&step_up.signature)?;
    context
        .companion_key
        .verify(
            &step_up_message(
                context.grant_id,
                context.host_ref,
                context.session_pair,
                command,
                state_version,
                &step_up.host_nonce,
                step_up.signed_at,
            ),
            &signature,
        )
        .map_err(|_| CompanionErrorV1::StepUpInvalid)
}

// ---------------------------------------------------------------------------
// Requests.

/// What the session key signs for one request.
pub fn request_message(
    session_pair: &str,
    attempt_id: &str,
    state_version: Option<&str>,
    command_digest: &[u8; 32],
    step_up: Option<&StepUpV1>,
) -> Vec<u8> {
    let step_up = step_up.map(|step_up| serde_json::to_vec(step_up).unwrap_or_default()).unwrap_or_default();
    transcript(
        REQUEST_DOMAIN,
        &[
            session_pair.as_bytes(),
            attempt_id.as_bytes(),
            state_version.unwrap_or_default().as_bytes(),
            command_digest,
            &step_up,
        ],
    )
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompanionRequestV1 {
    /// Unique per request in an app session. The Host refuses a repeat; an
    /// uncertain outcome is resolved by reading, never by resending.
    pub attempt_id: String,
    /// The state the user saw when acting. The Host refuses the action if
    /// that state has moved.
    pub state_version: Option<String>,
    pub command: CompanionCommandV1,
    pub step_up: Option<StepUpV1>,
    /// Ed25519 signature by the session key over `request_message`.
    pub signature: String,
}

/// Checks a request's form, the session's lifetime and its signature. The
/// caller then checks the attempt id is new, the grant's policy, the
/// step-up's nonce, and every piece of state the command relies on.
pub fn verify_request(
    request: &CompanionRequestV1,
    session: &VerifiedSessionV1,
    session_pair: &str,
    now: i64,
) -> Result<()> {
    if session.not_after <= now {
        return Err(CompanionErrorV1::SessionExpired);
    }
    if !valid_id(&request.attempt_id) || request.state_version.as_deref().is_some_and(|version| !valid_id(version)) {
        return Err(CompanionErrorV1::InvalidInput);
    }
    request.command.validate()?;
    let signature = decode_signature(&request.signature)?;
    UnparsedPublicKey::new(&ED25519, &session.session_key)
        .verify(
            &request_message(
                session_pair,
                &request.attempt_id,
                request.state_version.as_deref(),
                &command_digest(&request.command),
                request.step_up.as_ref(),
            ),
            &signature,
        )
        .map_err(|_| CompanionErrorV1::RequestSignatureInvalid)
}

#[cfg(test)]
mod tests;
