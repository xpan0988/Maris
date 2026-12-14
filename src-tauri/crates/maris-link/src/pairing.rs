//! Bridge pairing and reconnect, as both ends compute them: the messages,
//! the transcripts and confirmation tags, and the joiner's side of each
//! exchange. The Host's side (which offers, which pins, which windows are
//! open) stays with the Host, which keeps the state and the authority.
//!
//! Pairing. A one-time 8-digit code is the password of a SPAKE2 exchange
//! carried inside the query itself, so nothing that crosses the wire can be
//! checked against a guessed code offline. The Host answers with its SPAKE2
//! message and a key-confirmation tag over its offer; a joiner keeps only an
//! offer whose tag verifies, then proves the code and its device key on
//! `/join`, and checks the Host's signed acknowledgement.
//!
//! Reconnect. Only a pinned device reconnects, with fresh proof of its pinned
//! key over both nonces and both new transport keys.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use hkdf::Hkdf;
use rand::{rngs::OsRng, rngs::StdRng, RngCore, SeedableRng};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::transcript::{verify_bridge_transcript, TranscriptSigner};
use crate::{is_valid_host_ref, LinkError};

pub const PROTOCOL: &str = "pastey-bridge-auth-v1";
/// Offers one pairing attempt evaluates. Each forged offer is one guess
/// against the joiner's code, so the attempt stops after this many.
pub const MAX_OFFERS_PER_ATTEMPT: usize = 16;
pub const MAX_REQUEST_ID_LEN: usize = 64;
const SPAKE_ID_JOINER: &[u8] = b"pastey-bridge-auth-v1:joiner";
const SPAKE_ID_HOST: &[u8] = b"pastey-bridge-auth-v1:host";

pub const SIGN_PAIR_JOINER: &str = "pair-joiner";
pub const SIGN_PAIR_HOST: &str = "pair-host";
pub const SIGN_RECONNECT_OFFER: &str = "reconnect-offer";
pub const SIGN_RECONNECT_JOIN: &str = "reconnect-join";
pub const SIGN_RECONNECT_ACK: &str = "reconnect-ack";

/// What every refused pairing or reconnect step says, whatever failed.
pub const REFUSED: LinkError = LinkError("Bridge authentication failed.");

/// A pairing query: SPAKE2 message A for one attempt. Contains nothing
/// derived from the code that could be tested offline.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PairQuery {
    pub kind: String,
    pub protocol: String,
    pub request_id: String,
    pub pake: String,
}

/// A Host's answer for one open pairing code.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PairOffer {
    pub kind: String,
    pub protocol: String,
    pub request_id: String,
    pub pake: String,
    pub room_id: String,
    pub port: u16,
    pub expires_at: i64,
    pub transport_public_key: String,
    pub device_name: String,
    pub host_ref: String,
    pub device_public_key: String,
    pub confirm: String,
    /// For pairing through an internet carrier: the carrier keys at both
    /// ends of the stream that carried the query, `"{host}|{joiner}"`,
    /// under the code's key confirmation. A joiner that reached a stand-in
    /// for the Host (a substituted ticket) sees another key here and stops.
    /// Absent on a LAN, so LAN pairing is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReconnectQuery {
    pub kind: String,
    pub protocol: String,
    pub request_id: String,
    pub room_id: String,
    pub requester_host_ref: String,
    pub nonce: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReconnectOffer {
    pub kind: String,
    pub protocol: String,
    pub request_id: String,
    pub room_id: String,
    pub port: u16,
    pub expires_at: i64,
    pub transport_public_key: String,
    pub device_name: String,
    pub host_ref: String,
    pub server_nonce: String,
    pub signature: String,
}

/// Proof carried by `/join`. There is no unauthenticated join.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum JoinAuth {
    Pair {
        request_id: String,
        device_public_key: String,
        signature: String,
        confirm: String,
    },
    Reconnect {
        request_id: String,
        client_nonce: String,
        server_nonce: String,
        signature: String,
    },
}

/// The Host's acknowledgement of an authenticated `/join`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct JoinAck {
    pub signature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
}


/// A device's request to join a Bridge's room server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinRoomRequest {
    pub port: u16,
    pub device_name: String,
    pub transport_public_key: String,
    /// The joiner's HostRef. Required: a join without it is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_ref: Option<String>,
    /// Pairing or reconnect proof. A join without it is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<JoinAuth>,
}

/// The room server's answer to an accepted join.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinRoomResponse {
    pub device_name: String,
    pub expires_at: i64,
    pub transport_public_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_ref: Option<String>,
    /// The Host's signed acknowledgement of an authenticated join.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<JoinAck>,
}

/// The peer device a Bridge is pinned to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BridgePeerPin {
    pub peer_host_ref: String,
    pub peer_device_public_key: [u8; 32],
}

/// The two confirmation keys a pairing code yields.
#[derive(Clone)]
pub struct PairingKeys {
    pub host: [u8; 32],
    pub joiner: [u8; 32],
}

pub fn transcript(label: &str, fields: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(PROTOCOL.as_bytes());
    hasher.update(b"\0");
    hasher.update(&(label.len() as u64).to_be_bytes());
    hasher.update(label.as_bytes());
    for field in fields {
        hasher.update(&(field.len() as u64).to_be_bytes());
        hasher.update(field);
    }
    *hasher.finalize().as_bytes()
}

pub fn mac(key: &[u8; 32], digest: &[u8; 32]) -> blake3::Hash {
    blake3::keyed_hash(key, digest)
}

/// Constant-time comparison through `blake3::Hash` equality.
pub fn mac_matches(key: &[u8; 32], digest: &[u8; 32], encoded: &str) -> bool {
    blake3::Hash::from_hex(encoded).is_ok_and(|claimed| claimed == mac(key, digest))
}

pub fn random_32() -> [u8; 32] {
    let mut value = [0u8; 32];
    OsRng.fill_bytes(&mut value);
    value
}

pub fn decode_32(value: &str) -> Option<[u8; 32]> {
    STANDARD.decode(value).ok()?.try_into().ok()
}

pub fn valid_request_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_REQUEST_ID_LEN
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

pub fn pairing_keys(shared: &[u8]) -> PairingKeys {
    let hk = Hkdf::<Sha256>::new(Some(b"pastey-bridge-auth-v1:pair"), shared);
    let mut keys = PairingKeys {
        host: [0u8; 32],
        joiner: [0u8; 32],
    };
    hk.expand(b"host-confirm", &mut keys.host)
        .expect("32 bytes is a valid HKDF output");
    hk.expand(b"joiner-confirm", &mut keys.joiner)
        .expect("32 bytes is a valid HKDF output");
    keys
}

pub fn spake_ids() -> (Identity, Identity) {
    (Identity::new(SPAKE_ID_JOINER), Identity::new(SPAKE_ID_HOST))
}

#[allow(clippy::too_many_arguments)]
pub fn pair_offer_digest(
    request_id: &str,
    msg_a: &[u8],
    msg_b: &[u8],
    room_id: &str,
    port: u16,
    expires_at: i64,
    transport_public_key: &str,
    device_name: &str,
    host_ref: &str,
    device_public_key: &[u8; 32],
    carrier: Option<&str>,
) -> [u8; 32] {
    let port = port.to_be_bytes();
    let expires_at = expires_at.to_be_bytes();
    let mut fields: Vec<&[u8]> = vec![
        request_id.as_bytes(),
        msg_a,
        msg_b,
        room_id.as_bytes(),
        &port,
        &expires_at,
        transport_public_key.as_bytes(),
        device_name.as_bytes(),
        host_ref.as_bytes(),
        device_public_key,
    ];
    if let Some(carrier) = carrier {
        fields.push(carrier.as_bytes());
    }
    transcript("pair-offer", &fields)
}

pub fn pair_join_digest(
    offer_digest: &[u8; 32],
    request: &JoinRoomRequest,
    device_public_key: &[u8; 32],
) -> [u8; 32] {
    transcript(
        "pair-join",
        &[
            offer_digest,
            request.transport_public_key.as_bytes(),
            &request.port.to_be_bytes(),
            request.device_name.as_bytes(),
            request.host_ref.as_deref().unwrap_or("").as_bytes(),
            device_public_key,
        ],
    )
}

pub fn pair_ack_digest(join_digest: &[u8; 32]) -> [u8; 32] {
    transcript("pair-ack", &[join_digest])
}

// ---------------------------------------------------------------------------
// Pairing: joiner side
// ---------------------------------------------------------------------------

/// One joiner pairing attempt with one code.
pub struct PairAttempt {
    code: String,
    seed: [u8; 32],
    msg_a: Vec<u8>,
    request_id: String,
    evaluated: usize,
    /// Through an internet carrier: the `"{host}|{joiner}"` carrier keys
    /// the offer must be bound to.
    carrier: Option<String>,
}

/// An offer whose key confirmation proved knowledge of the same code.
#[derive(Clone)]
pub struct VerifiedPairOffer {
    pub offer: PairOffer,
    pub device_public_key: [u8; 32],
    offer_digest: [u8; 32],
    keys: PairingKeys,
}

impl PairAttempt {
    pub fn new(code: &str) -> Self {
        let seed = random_32();
        let (id_a, id_b) = spake_ids();
        // The SPAKE2 state is consumed by each finish. Recreating it from one
        // seed lets an attempt check several offers with the same message A.
        let (_, msg_a) = Spake2::<Ed25519Group>::start_a_with_rng(
            &Password::new(code.as_bytes()),
            &id_a,
            &id_b,
            StdRng::from_seed(seed),
        );
        Self {
            code: code.to_string(),
            seed,
            msg_a,
            request_id: uuid::Uuid::new_v4().to_string(),
            evaluated: 0,
            carrier: None,
        }
    }

    /// An attempt through an internet carrier, from carrier key `joiner` to
    /// the Host carrier key `host` it dialled.
    pub fn over_carrier(code: &str, host: &str, joiner: &str) -> Self {
        Self {
            carrier: Some(format!("{host}|{joiner}")),
            ..Self::new(code)
        }
    }

    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// Offers this attempt has checked against its code so far.
    pub fn offers_evaluated(&self) -> usize {
        self.evaluated
    }

    pub fn query(&self) -> PairQuery {
        PairQuery {
            kind: "pair_query".into(),
            protocol: PROTOCOL.into(),
            request_id: self.request_id.clone(),
            pake: STANDARD.encode(&self.msg_a),
        }
    }

    /// Checks one offer. Offers for other requests are ignored for free;
    /// every other offer counts against `MAX_OFFERS_PER_ATTEMPT`.
    pub fn verify_offer(&mut self, offer: &PairOffer) -> Option<VerifiedPairOffer> {
        if offer.kind != "pair_offer"
            || offer.protocol != PROTOCOL
            || offer.request_id != self.request_id
            || offer.carrier != self.carrier
            || self.evaluated >= MAX_OFFERS_PER_ATTEMPT
        {
            return None;
        }
        self.evaluated += 1;
        let msg_b = STANDARD
            .decode(&offer.pake)
            .ok()
            .filter(|msg| msg.len() == 33)?;
        let device_public_key = decode_32(&offer.device_public_key)?;
        decode_32(&offer.transport_public_key)?;
        is_valid_host_ref(&offer.host_ref).then_some(())?;
        let (id_a, id_b) = spake_ids();
        let (spake, msg_a) = Spake2::<Ed25519Group>::start_a_with_rng(
            &Password::new(self.code.as_bytes()),
            &id_a,
            &id_b,
            StdRng::from_seed(self.seed),
        );
        if msg_a != self.msg_a {
            return None;
        }
        let shared = spake.finish(&msg_b).ok()?;
        let keys = pairing_keys(&shared);
        let offer_digest = pair_offer_digest(
            &offer.request_id,
            &self.msg_a,
            &msg_b,
            &offer.room_id,
            offer.port,
            offer.expires_at,
            &offer.transport_public_key,
            &offer.device_name,
            &offer.host_ref,
            &device_public_key,
            offer.carrier.as_deref(),
        );
        if !mac_matches(&keys.host, &offer_digest, &offer.confirm) {
            return None;
        }
        Some(VerifiedPairOffer {
            offer: offer.clone(),
            device_public_key,
            offer_digest,
            keys,
        })
    }
}

impl VerifiedPairOffer {
    /// Adds this joiner's proof to its `/join` request.
    pub fn authenticate_join(
        &self,
        identity: &impl TranscriptSigner,
        request: &mut JoinRoomRequest,
    ) -> [u8; 32] {
        let device_public_key = identity.public_key();
        let join_digest = pair_join_digest(&self.offer_digest, request, &device_public_key);
        request.auth = Some(JoinAuth::Pair {
            request_id: self.offer.request_id.clone(),
            device_public_key: STANDARD.encode(device_public_key),
            signature: STANDARD
                .encode(identity.sign_bridge_transcript(SIGN_PAIR_JOINER, &join_digest)),
            confirm: mac(&self.keys.joiner, &join_digest).to_hex().to_string(),
        });
        join_digest
    }

    /// Verifies the Host's answer: same key and HostRef as the confirmed
    /// offer, a signature by the confirmed device key, and the Host's tag.
    pub fn verify_ack(
        &self,
        join_digest: &[u8; 32],
        response: &JoinRoomResponse,
    ) -> Result<(), LinkError> {
        if response.transport_public_key != self.offer.transport_public_key
            || response.host_ref.as_deref() != Some(self.offer.host_ref.as_str())
        {
            return Err(REFUSED);
        }
        let ack = response.auth.as_ref().ok_or(REFUSED)?;
        let signature = STANDARD.decode(&ack.signature).map_err(|_| REFUSED)?;
        if !verify_bridge_transcript(
            &self.device_public_key,
            SIGN_PAIR_HOST,
            join_digest,
            &signature,
        ) {
            return Err(REFUSED);
        }
        let confirm = ack.confirm.as_deref().ok_or(REFUSED)?;
        if !mac_matches(&self.keys.host, &pair_ack_digest(join_digest), confirm) {
            return Err(REFUSED);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Reconnect
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn reconnect_offer_digest(
    request_id: &str,
    room_id: &str,
    client_nonce: &[u8; 32],
    server_nonce: &[u8; 32],
    port: u16,
    expires_at: i64,
    transport_public_key: &str,
    device_name: &str,
    host_ref: &str,
    requester_host_ref: &str,
) -> [u8; 32] {
    transcript(
        "reconnect-offer",
        &[
            request_id.as_bytes(),
            room_id.as_bytes(),
            client_nonce,
            server_nonce,
            &port.to_be_bytes(),
            &expires_at.to_be_bytes(),
            transport_public_key.as_bytes(),
            device_name.as_bytes(),
            host_ref.as_bytes(),
            requester_host_ref.as_bytes(),
        ],
    )
}

pub fn reconnect_join_digest(
    room_id: &str,
    request_id: &str,
    client_nonce: &[u8; 32],
    server_nonce: &[u8; 32],
    responder_transport_key: &str,
    request: &JoinRoomRequest,
) -> [u8; 32] {
    transcript(
        "reconnect-join",
        &[
            room_id.as_bytes(),
            request_id.as_bytes(),
            client_nonce,
            server_nonce,
            responder_transport_key.as_bytes(),
            request.transport_public_key.as_bytes(),
            &request.port.to_be_bytes(),
            request.device_name.as_bytes(),
            request.host_ref.as_deref().unwrap_or("").as_bytes(),
        ],
    )
}

/// One requester reconnect attempt for one pinned Bridge.
pub struct ReconnectAttempt {
    request_id: String,
    room_id: String,
    nonce: [u8; 32],
    local_host_ref: String,
    pin: BridgePeerPin,
}

/// A reconnect offer signed by the pinned device for this attempt.
pub struct VerifiedReconnectOffer {
    pub offer: ReconnectOffer,
    server_nonce: [u8; 32],
}

impl ReconnectAttempt {
    /// Completes a known-device connect: the Bridge id comes from the
    /// receiver's offer, which must be signed by the remembered key for this
    /// request's nonce.
    pub fn for_known_connect(
        request_id: &str,
        room_id: &str,
        nonce: [u8; 32],
        local_host_ref: &(impl AsRef<str> + ?Sized),
        pin: BridgePeerPin,
    ) -> Self {
        Self {
            request_id: request_id.to_string(),
            room_id: room_id.to_string(),
            nonce,
            local_host_ref: local_host_ref.as_ref().to_string(),
            pin,
        }
    }

    pub fn new(room_id: &str, local_host_ref: &(impl AsRef<str> + ?Sized), pin: BridgePeerPin) -> Self {
        Self {
            request_id: uuid::Uuid::new_v4().to_string(),
            room_id: room_id.to_string(),
            nonce: random_32(),
            local_host_ref: local_host_ref.as_ref().to_string(),
            pin,
        }
    }

    /// The pinned peer this attempt looks for.
    pub fn peer_host_ref(&self) -> &str {
        &self.pin.peer_host_ref
    }

    /// The device key the pinned peer must sign with.
    pub fn pinned_device_public_key(&self) -> [u8; 32] {
        self.pin.peer_device_public_key
    }

    pub fn query(&self) -> ReconnectQuery {
        ReconnectQuery {
            kind: "reconnect_query".into(),
            protocol: PROTOCOL.into(),
            request_id: self.request_id.clone(),
            room_id: self.room_id.clone(),
            requester_host_ref: self.local_host_ref.clone(),
            nonce: STANDARD.encode(self.nonce),
        }
    }

    pub fn verify_offer(&self, offer: &ReconnectOffer) -> Option<VerifiedReconnectOffer> {
        if offer.kind != "reconnect_offer"
            || offer.protocol != PROTOCOL
            || offer.request_id != self.request_id
            || offer.room_id != self.room_id
            || offer.host_ref != self.pin.peer_host_ref
        {
            return None;
        }
        let server_nonce = decode_32(&offer.server_nonce)?;
        decode_32(&offer.transport_public_key)?;
        let digest = reconnect_offer_digest(
            &offer.request_id,
            &offer.room_id,
            &self.nonce,
            &server_nonce,
            offer.port,
            offer.expires_at,
            &offer.transport_public_key,
            &offer.device_name,
            &offer.host_ref,
            &self.local_host_ref,
        );
        let signature = STANDARD.decode(&offer.signature).ok()?;
        verify_bridge_transcript(
            &self.pin.peer_device_public_key,
            SIGN_RECONNECT_OFFER,
            &digest,
            &signature,
        )
        .then(|| VerifiedReconnectOffer {
            offer: offer.clone(),
            server_nonce,
        })
    }

    /// Adds this requester's fresh proof to its `/join` request.
    pub fn authenticate_join(
        &self,
        identity: &impl TranscriptSigner,
        verified: &VerifiedReconnectOffer,
        request: &mut JoinRoomRequest,
    ) -> [u8; 32] {
        let digest = reconnect_join_digest(
            &self.room_id,
            &self.request_id,
            &self.nonce,
            &verified.server_nonce,
            &verified.offer.transport_public_key,
            request,
        );
        request.auth = Some(JoinAuth::Reconnect {
            request_id: self.request_id.clone(),
            client_nonce: STANDARD.encode(self.nonce),
            server_nonce: STANDARD.encode(verified.server_nonce),
            signature: STANDARD
                .encode(identity.sign_bridge_transcript(SIGN_RECONNECT_JOIN, &digest)),
        });
        digest
    }

    pub fn verify_ack(
        &self,
        verified: &VerifiedReconnectOffer,
        digest: &[u8; 32],
        response: &JoinRoomResponse,
    ) -> Result<(), LinkError> {
        if response.transport_public_key != verified.offer.transport_public_key
            || response.host_ref.as_deref() != Some(self.pin.peer_host_ref.as_str())
        {
            return Err(REFUSED);
        }
        let ack = response.auth.as_ref().ok_or(REFUSED)?;
        let signature = STANDARD.decode(&ack.signature).map_err(|_| REFUSED)?;
        if !verify_bridge_transcript(
            &self.pin.peer_device_public_key,
            SIGN_RECONNECT_ACK,
            digest,
            &signature,
        ) {
            return Err(REFUSED);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// The Host's side of one exchange
// ---------------------------------------------------------------------------
//
// What a Host computes and checks for one offer and one join. Which offers
// it makes, how long it remembers them, and which device it pins stay with
// the Host: the desktop's Bridge (`bridge_auth.rs`) and the companion link
// keep their own state around these.

/// What a Host offers a joiner: where its room server is (a Bridge), or the
/// companion link's fixed id with port 0 (a phone, which never listens).
pub struct OfferedRoom<'a> {
    pub room_id: &'a str,
    pub port: u16,
    pub expires_at: i64,
    pub transport_public_key: &'a str,
    pub device_name: &'a str,
    pub host_ref: &'a str,
}

/// An offer this Host made for one query, with what checking its join needs.
pub struct HostPairing {
    pub offer: PairOffer,
    pub offer_digest: [u8; 32],
    pub keys: PairingKeys,
}

/// Answers one pairing query with `code`. `None` when message A is not a
/// SPAKE2 message; a wrong code still gets an offer, which the joiner's tag
/// check then refuses, so nothing here tells a guesser whether it was right.
pub fn host_pair_offer(
    query: &PairQuery,
    msg_a: &[u8],
    code: &str,
    room: &OfferedRoom<'_>,
    device_public_key: &[u8; 32],
    carrier: Option<&str>,
) -> Option<HostPairing> {
    let (id_a, id_b) = spake_ids();
    let (spake, msg_b) = Spake2::<Ed25519Group>::start_b(&Password::new(code.as_bytes()), &id_a, &id_b);
    let shared = spake.finish(msg_a).ok()?;
    let keys = pairing_keys(&shared);
    let offer_digest = pair_offer_digest(
        &query.request_id,
        msg_a,
        &msg_b,
        room.room_id,
        room.port,
        room.expires_at,
        room.transport_public_key,
        room.device_name,
        room.host_ref,
        device_public_key,
        carrier,
    );
    let offer = PairOffer {
        kind: "pair_offer".into(),
        protocol: PROTOCOL.into(),
        request_id: query.request_id.clone(),
        pake: STANDARD.encode(&msg_b),
        room_id: room.room_id.to_string(),
        port: room.port,
        expires_at: room.expires_at,
        transport_public_key: room.transport_public_key.to_string(),
        device_name: room.device_name.to_string(),
        host_ref: room.host_ref.to_string(),
        device_public_key: STANDARD.encode(device_public_key),
        confirm: mac(&keys.host, &offer_digest).to_hex().to_string(),
        carrier: carrier.map(str::to_owned),
    };
    Some(HostPairing { offer, offer_digest, keys })
}

/// Checks a pairing `/join` against the offer it answers: the joiner's code
/// tag and its device signature over the whole transcript. Returns the
/// joiner's device key and the join digest.
pub fn verify_pair_join(
    offer_digest: &[u8; 32],
    keys: &PairingKeys,
    request: &JoinRoomRequest,
) -> Result<([u8; 32], [u8; 32]), LinkError> {
    let Some(JoinAuth::Pair { device_public_key, signature, confirm, .. }) = &request.auth else {
        return Err(REFUSED);
    };
    let device_public_key = decode_32(device_public_key).ok_or(REFUSED)?;
    let join_digest = pair_join_digest(offer_digest, request, &device_public_key);
    if !mac_matches(&keys.joiner, &join_digest, confirm) {
        return Err(REFUSED);
    }
    let signature = STANDARD.decode(signature).map_err(|_| REFUSED)?;
    if !verify_bridge_transcript(&device_public_key, SIGN_PAIR_JOINER, &join_digest, &signature) {
        return Err(REFUSED);
    }
    Ok((device_public_key, join_digest))
}

/// The Host's acknowledgement of a verified pairing join.
pub fn pair_ack(keys: &PairingKeys, join_digest: &[u8; 32], identity: &impl TranscriptSigner) -> JoinAck {
    JoinAck {
        signature: STANDARD.encode(identity.sign_bridge_transcript(SIGN_PAIR_HOST, join_digest)),
        confirm: Some(mac(&keys.host, &pair_ack_digest(join_digest)).to_hex().to_string()),
    }
}

/// A reconnect offer for `query`, signed by this Host's device key, with a
/// fresh single-use `server_nonce` the Host remembers until the join.
pub fn sign_reconnect_offer(
    query: &ReconnectQuery,
    client_nonce: &[u8; 32],
    server_nonce: &[u8; 32],
    room: &OfferedRoom<'_>,
    identity: &impl TranscriptSigner,
) -> ReconnectOffer {
    let digest = reconnect_offer_digest(
        &query.request_id,
        room.room_id,
        client_nonce,
        server_nonce,
        room.port,
        room.expires_at,
        room.transport_public_key,
        room.device_name,
        room.host_ref,
        &query.requester_host_ref,
    );
    ReconnectOffer {
        kind: "reconnect_offer".into(),
        protocol: PROTOCOL.into(),
        request_id: query.request_id.clone(),
        room_id: room.room_id.to_string(),
        port: room.port,
        expires_at: room.expires_at,
        transport_public_key: room.transport_public_key.to_string(),
        device_name: room.device_name.to_string(),
        host_ref: room.host_ref.to_string(),
        server_nonce: STANDARD.encode(server_nonce),
        signature: STANDARD.encode(identity.sign_bridge_transcript(SIGN_RECONNECT_OFFER, &digest)),
    }
}

/// What a reconnect `/join` must match: the challenge this Host issued.
pub struct ReconnectChallenge<'a> {
    pub room_id: &'a str,
    pub request_id: &'a str,
    pub client_nonce: &'a [u8; 32],
    pub server_nonce: &'a [u8; 32],
    pub responder_transport_key: &'a str,
}

/// Checks a reconnect `/join`'s signature by the pinned device key over both
/// nonces and both transport keys. The caller has matched the nonces and the
/// requester against its own challenge and pin. Returns the join digest.
pub fn verify_reconnect_join(
    challenge: &ReconnectChallenge<'_>,
    request: &JoinRoomRequest,
    pinned_device_public_key: &[u8; 32],
) -> Result<[u8; 32], LinkError> {
    let Some(JoinAuth::Reconnect { request_id, client_nonce, server_nonce, signature }) = &request.auth else {
        return Err(REFUSED);
    };
    if request_id != challenge.request_id
        || decode_32(client_nonce).as_ref() != Some(challenge.client_nonce)
        || decode_32(server_nonce).as_ref() != Some(challenge.server_nonce)
        || decode_32(&request.transport_public_key).is_none()
    {
        return Err(REFUSED);
    }
    let digest = reconnect_join_digest(
        challenge.room_id,
        challenge.request_id,
        challenge.client_nonce,
        challenge.server_nonce,
        challenge.responder_transport_key,
        request,
    );
    let signature = STANDARD.decode(signature).map_err(|_| REFUSED)?;
    if !verify_bridge_transcript(pinned_device_public_key, SIGN_RECONNECT_JOIN, &digest, &signature) {
        return Err(REFUSED);
    }
    Ok(digest)
}

/// The Host's acknowledgement of a verified reconnect join.
pub fn reconnect_ack(digest: &[u8; 32], identity: &impl TranscriptSigner) -> JoinAck {
    JoinAck {
        signature: STANDARD.encode(identity.sign_bridge_transcript(SIGN_RECONNECT_ACK, digest)),
        confirm: None,
    }
}
