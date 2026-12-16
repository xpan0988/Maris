//! The companion link: how a phone reaches a Host it is paired with, proves
//! which device it is, and then carries the Companion protocol
//! (docs/research/mobile-product-definition.md §7.3).
//!
//! Only the phone dials. It opens one stream to the Host's carrier key with
//! the tunnel header `Companion`, then:
//! 1. `LinkOpenV1`: a pairing query (first time, with the code the Host
//!    shows) or a reconnect query (a phone the Host pinned);
//! 2. the Host's `LinkOfferV1`, proved by the code or by its pinned key;
//! 3. the phone's `/join` (`JoinRoomRequest`), signed by its device key;
//! 4. the Host's `LinkJoinedV1`, signed by its device key.
//!
//! Both proofs are the Bridge's own (`maris-link`), bound to this link by a
//! fixed room id that no Bridge uses and by both carrier keys, so neither a
//! Bridge offer nor a stream through another carrier key can stand in. Both
//! ends then name the link session by its join digest (`session_pair`), and
//! the stream carries `LinkCallV1` from the phone and `HostFrameV1` back.
//!
//! This module holds no transport and no Host state: the phone's side is a
//! small state machine fed with the frames it reads.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

use maris_link::pairing::{
    BridgePeerPin, JoinRoomRequest, JoinRoomResponse, PairAttempt, PairOffer, PairQuery, ReconnectAttempt,
    ReconnectOffer, ReconnectQuery, VerifiedPairOffer, VerifiedReconnectOffer,
};
use maris_link::transcript::TranscriptSigner;

use crate::{CompanionRequestV1, EnrollmentV1, SessionProofV1};

/// The room id every companion pairing and reconnect is bound to. Bridges
/// use UUIDs, so no Bridge offer or join verifies here, nor the reverse.
pub const COMPANION_ROOM: &str = "maris-companion-link";
/// The largest frame either side reads on a companion stream.
pub const MAX_LINK_FRAME_BYTES: usize = 256 * 1024;

/// The most file bytes one `Upload` or `Download` frame carries: base64 of
/// it fits a frame with room to spare.
pub const TRANSFER_CHUNK_BYTES: usize = 128 * 1024;

const BINDING_DOMAIN: &[u8] = b"maris-companion-carrier-binding-v1\0";
const SESSION_PAIR_DOMAIN: &[u8] = b"maris-companion-link-session-v1\0";

/// What both proofs carry as the transport key: a digest of the Host's and
/// the phone's carrier keys, so a proof made through one carrier connection
/// never verifies through another.
pub fn carrier_binding(host_carrier_key: &str, phone_carrier_key: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BINDING_DOMAIN);
    for key in [host_carrier_key, phone_carrier_key] {
        hasher.update(&(key.len() as u64).to_be_bytes());
        hasher.update(key.as_bytes());
    }
    STANDARD.encode(hasher.finalize().as_bytes())
}

/// The link session's name, which every app-session proof and request is
/// signed over. Both ends derive it from the join digest they verified.
pub fn session_pair(join_digest: &[u8; 32]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(SESSION_PAIR_DOMAIN);
    hasher.update(join_digest);
    format!("link-{}", &hasher.finalize().to_hex()[..32])
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

/// The phone's first message on a companion stream.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkOpenV1 {
    Pair { query: PairQuery },
    Reconnect { query: ReconnectQuery },
}

/// The Host's answer to `LinkOpenV1`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkOfferV1 {
    Pair { offer: PairOffer },
    Reconnect { offer: ReconnectOffer },
    Refused(LinkRefusalV1),
}

/// The Host's answer to the phone's `/join`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkJoinedV1 {
    Joined { response: JoinRoomResponse },
    Refused(LinkRefusalV1),
}

/// Why a step of the link was refused. Safe to show.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRefusalV1 {
    pub code: String,
    pub message: String,
}

impl LinkRefusalV1 {
    pub fn new(code: &str, message: &str) -> Self {
        Self { code: code.into(), message: message.into() }
    }

    /// Whatever failed in a proof, the phone hears the same thing.
    pub fn not_proved() -> Self {
        Self::new(
            "companion_link_not_proved",
            "The computer could not be confirmed. Check the code, or pair this phone again.",
        )
    }
}

/// One call from the phone on an open link. `id` is the phone's, echoed in
/// the reply; it orders nothing and authorises nothing.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkCallV1 {
    pub id: u64,
    pub call: CallV1,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "call", content = "args", rename_all = "snake_case")]
pub enum CallV1 {
    /// A one-shot nonce for enrollment or for opening the app session.
    Nonce,
    /// Asks to become this Host's Companion. Grants nothing by itself.
    Enroll(EnrollmentV1),
    /// Opens the app session on this link.
    OpenSession(SessionProofV1),
    /// A one-shot nonce for a step-up confirmation.
    StepUpNonce,
    /// One request on the allow-list, signed by the app-session key.
    Request(CompanionRequestV1),
    /// The next bytes of a file a `ShareFile` request announced, at
    /// `offset`. The upload id the Host gave is good only on this link,
    /// while its app session is open, and the whole file is checked against
    /// the digest the request signed.
    Upload(ChunkV1),
    /// Bytes of an item `FetchShared` opened, from `offset`; the same
    /// limits apply.
    Download(ChunkAtV1),
}

/// File bytes at an offset, base64 (at most `TRANSFER_CHUNK_BYTES`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChunkV1 {
    pub transfer_id: String,
    pub offset: u64,
    pub bytes: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChunkAtV1 {
    pub transfer_id: String,
    pub offset: u64,
}

impl ChunkV1 {
    /// The bytes, when the frame is well formed and within bounds.
    pub fn decoded(&self) -> Option<Vec<u8>> {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        if !crate::valid_id(&self.transfer_id) || self.bytes.len() > TRANSFER_CHUNK_BYTES.div_ceil(3) * 4 {
            return None;
        }
        STANDARD.decode(&self.bytes).ok().filter(|bytes| !bytes.is_empty() && bytes.len() <= TRANSFER_CHUNK_BYTES)
    }
}

/// What the Host sends on an open link.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
pub enum HostFrameV1 {
    Reply { id: u64, outcome: OutcomeV1 },
    /// Something the phone shows changed; it reads again. Sent only while
    /// an app session is open on the link.
    Event { event: LinkEventV1 },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LinkEventV1 {
    /// The attention list's version moved.
    AttentionChanged { version: String },
    /// What this Host holds for the phone, or has from it, changed:
    /// `ListShared` reads it.
    SharedChanged { version: String },
}

/// What `OpenSession` answers: until when the app session lasts, and the
/// grant it is under, which a step-up signs over, with the step-up policy
/// the user set for it at this Host.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionOpenedV1 {
    pub not_after: i64,
    pub grant_id: String,
    pub step_up_policy: crate::StepUpPolicyV1,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum OutcomeV1 {
    Ok { value: serde_json::Value },
    Refused { code: String, message: String },
}

// ---------------------------------------------------------------------------
// The phone's side
// ---------------------------------------------------------------------------

/// A Host the phone has proved on this link session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkedHostV1 {
    /// What to pin, and to reconnect with next time.
    pub pin: BridgePeerPin,
    pub device_name: String,
    /// The link session's name for app-session proofs and requests.
    pub session_pair: String,
}

/// The phone's identity on a link.
pub struct PhoneV1<'a> {
    pub host_ref: &'a str,
    pub device_name: &'a str,
    pub carrier_key: &'a str,
}

fn join_request(phone: &PhoneV1<'_>, binding: &str) -> JoinRoomRequest {
    JoinRoomRequest {
        port: 0,
        device_name: phone.device_name.to_owned(),
        transport_public_key: binding.to_owned(),
        host_ref: Some(phone.host_ref.to_owned()),
        auth: None,
    }
}

/// Pairing with the code the Host shows, through the Host carrier key its
/// ticket names.
pub struct PairingClient {
    attempt: PairAttempt,
    binding: String,
}

impl PairingClient {
    pub fn new(code: &str, host_carrier_key: &str, phone_carrier_key: &str) -> Self {
        Self {
            attempt: PairAttempt::over_carrier(code, host_carrier_key, phone_carrier_key),
            binding: carrier_binding(host_carrier_key, phone_carrier_key),
        }
    }

    pub fn open(&self) -> LinkOpenV1 {
        LinkOpenV1::Pair { query: self.attempt.query() }
    }

    /// Checks the Host's offer against the code and the carrier keys, and
    /// returns the `/join` to send.
    pub fn join(
        &mut self,
        offer: &LinkOfferV1,
        phone: &PhoneV1<'_>,
        identity: &impl TranscriptSigner,
    ) -> Result<PendingLink, LinkRefusalV1> {
        let offer = match offer {
            LinkOfferV1::Pair { offer } => offer,
            LinkOfferV1::Refused(refusal) => return Err(refusal.clone()),
            LinkOfferV1::Reconnect { .. } => return Err(LinkRefusalV1::not_proved()),
        };
        if offer.room_id != COMPANION_ROOM || offer.port != 0 || offer.transport_public_key != self.binding {
            return Err(LinkRefusalV1::not_proved());
        }
        let verified = self.attempt.verify_offer(offer).ok_or_else(LinkRefusalV1::not_proved)?;
        let mut request = join_request(phone, &self.binding);
        let digest = verified.authenticate_join(identity, &mut request);
        Ok(PendingLink { proof: Proof::Pair(Box::new(verified)), digest, request })
    }
}

/// Coming back to a Host this phone pinned when it paired.
pub struct ReconnectClient {
    attempt: ReconnectAttempt,
    binding: String,
}

impl ReconnectClient {
    pub fn new(pin: BridgePeerPin, phone_host_ref: &str, host_carrier_key: &str, phone_carrier_key: &str) -> Self {
        Self {
            attempt: ReconnectAttempt::new(COMPANION_ROOM, phone_host_ref, pin),
            binding: carrier_binding(host_carrier_key, phone_carrier_key),
        }
    }

    pub fn open(&self) -> LinkOpenV1 {
        LinkOpenV1::Reconnect { query: self.attempt.query() }
    }

    /// Checks the offer is signed by the pinned key for this attempt and
    /// these carrier keys, and returns the `/join` to send.
    pub fn join(
        self,
        offer: &LinkOfferV1,
        phone: &PhoneV1<'_>,
        identity: &impl TranscriptSigner,
    ) -> Result<PendingLink, LinkRefusalV1> {
        let offer = match offer {
            LinkOfferV1::Reconnect { offer } => offer,
            LinkOfferV1::Refused(refusal) => return Err(refusal.clone()),
            LinkOfferV1::Pair { .. } => return Err(LinkRefusalV1::not_proved()),
        };
        if offer.port != 0 || offer.transport_public_key != self.binding {
            return Err(LinkRefusalV1::not_proved());
        }
        let verified = self.attempt.verify_offer(offer).ok_or_else(LinkRefusalV1::not_proved)?;
        let mut request = join_request(phone, &self.binding);
        let digest = self.attempt.authenticate_join(identity, &verified, &mut request);
        Ok(PendingLink { proof: Proof::Reconnect(Box::new((self.attempt, verified))), digest, request })
    }
}

enum Proof {
    Pair(Box<VerifiedPairOffer>),
    Reconnect(Box<(ReconnectAttempt, VerifiedReconnectOffer)>),
}

/// A `/join` sent, waiting for the Host's signed answer.
pub struct PendingLink {
    proof: Proof,
    digest: [u8; 32],
    /// The `/join` to send.
    pub request: JoinRoomRequest,
}

impl PendingLink {
    /// Checks the Host's signed answer and names the link session.
    pub fn finish(self, joined: &LinkJoinedV1) -> Result<LinkedHostV1, LinkRefusalV1> {
        let response = match joined {
            LinkJoinedV1::Joined { response } => response,
            LinkJoinedV1::Refused(refusal) => return Err(refusal.clone()),
        };
        let (pin, device_name) = match &self.proof {
            Proof::Pair(verified) => {
                verified.verify_ack(&self.digest, response).map_err(|_| LinkRefusalV1::not_proved())?;
                (
                    BridgePeerPin {
                        peer_host_ref: verified.offer.host_ref.clone(),
                        peer_device_public_key: verified.device_public_key,
                    },
                    verified.offer.device_name.clone(),
                )
            }
            Proof::Reconnect(proof) => {
                let (attempt, verified) = proof.as_ref();
                attempt
                    .verify_ack(verified, &self.digest, response)
                    .map_err(|_| LinkRefusalV1::not_proved())?;
                (
                    BridgePeerPin {
                        peer_host_ref: verified.offer.host_ref.clone(),
                        peer_device_public_key: attempt.pinned_device_public_key(),
                    },
                    verified.offer.device_name.clone(),
                )
            }
        };
        Ok(LinkedHostV1 { pin, device_name, session_pair: session_pair(&self.digest) })
    }
}

#[cfg(test)]
mod tests;
