//! The phone's side of the companion link against a Host built from the
//! shared Host helpers. Runs wherever the phone does (the iOS simulator
//! included).

use maris_link::pairing::{
    host_pair_offer, pair_ack, reconnect_ack, sign_reconnect_offer, verify_pair_join, verify_reconnect_join,
    OfferedRoom, ReconnectChallenge,
};
use maris_link::transcript::sign_bridge_transcript;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};

use super::*;

struct Identity(Ed25519KeyPair);

impl Identity {
    fn new() -> Self {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Self(Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap())
    }
}

impl TranscriptSigner for Identity {
    fn public_key(&self) -> [u8; 32] {
        self.0.public_key().as_ref().try_into().unwrap()
    }
    fn sign_bridge_transcript(&self, purpose: &str, digest: &[u8; 32]) -> [u8; 64] {
        sign_bridge_transcript(&self.0, purpose, digest)
    }
}

const HOST_REF: &str = "host:v1:1111111111111111111111111111111111111111111111111111111111111111";
const PHONE_REF: &str = "host:v1:2222222222222222222222222222222222222222222222222222222222222222";
const HOST_KEY: &str = "host-carrier";
const PHONE_KEY: &str = "phone-carrier";

fn phone() -> PhoneV1<'static> {
    PhoneV1 { host_ref: PHONE_REF, device_name: "iPhone", carrier_key: PHONE_KEY }
}

fn room<'a>(binding: &'a str, room_id: &'a str) -> OfferedRoom<'a> {
    OfferedRoom { room_id, port: 0, expires_at: 0, transport_public_key: binding, device_name: "Mac", host_ref: HOST_REF }
}

fn pair_query(open: &LinkOpenV1) -> &PairQuery {
    match open {
        LinkOpenV1::Pair { query } => query,
        LinkOpenV1::Reconnect { .. } => panic!("expected a pairing query"),
    }
}

#[test]
fn pairing_proves_both_devices_and_names_one_session_on_both_ends() {
    let (host, me) = (Identity::new(), Identity::new());
    let binding = carrier_binding(HOST_KEY, PHONE_KEY);
    let mut client = PairingClient::new("24681357", HOST_KEY, PHONE_KEY);
    let open = client.open();
    let query = pair_query(&open);
    let msg_a = STANDARD.decode(&query.pake).unwrap();
    let carrier = format!("{HOST_KEY}|{PHONE_KEY}");
    let pairing =
        host_pair_offer(query, &msg_a, "24681357", &room(&binding, COMPANION_ROOM), &host.public_key(), Some(&carrier)).unwrap();
    let pending = client.join(&LinkOfferV1::Pair { offer: pairing.offer.clone() }, &phone(), &me).unwrap();

    let (device_key, join_digest) = verify_pair_join(&pairing.offer_digest, &pairing.keys, &pending.request).unwrap();
    assert_eq!(device_key, me.public_key());
    let response = JoinRoomResponse {
        device_name: "Mac".into(),
        expires_at: 0,
        transport_public_key: binding.clone(),
        host_ref: Some(HOST_REF.into()),
        auth: Some(pair_ack(&pairing.keys, &join_digest, &host)),
    };
    let linked = pending.finish(&LinkJoinedV1::Joined { response }).unwrap();
    assert_eq!(linked.pin, BridgePeerPin { peer_host_ref: HOST_REF.into(), peer_device_public_key: host.public_key() });
    assert_eq!(linked.session_pair, session_pair(&join_digest));
}

#[test]
fn an_offer_for_other_carrier_keys_or_a_bridge_is_refused() {
    let host = Identity::new();
    let carrier = format!("{HOST_KEY}|{PHONE_KEY}");
    for (binding, room_id) in [
        (carrier_binding("someone-else", PHONE_KEY), COMPANION_ROOM),
        (carrier_binding(HOST_KEY, PHONE_KEY), "a1b2c3d4-bridge"),
    ] {
        let mut client = PairingClient::new("24681357", HOST_KEY, PHONE_KEY);
        let open = client.open();
        let query = pair_query(&open);
        let msg_a = STANDARD.decode(&query.pake).unwrap();
        let pairing =
            host_pair_offer(query, &msg_a, "24681357", &room(&binding, room_id), &host.public_key(), Some(&carrier)).unwrap();
        let refused = client.join(&LinkOfferV1::Pair { offer: pairing.offer }, &phone(), &Identity::new());
        assert_eq!(refused.err(), Some(LinkRefusalV1::not_proved()));
    }
}

#[test]
fn reconnect_needs_the_pinned_host_and_names_a_new_session() {
    let (host, me) = (Identity::new(), Identity::new());
    let binding = carrier_binding(HOST_KEY, PHONE_KEY);
    let pin = BridgePeerPin { peer_host_ref: HOST_REF.into(), peer_device_public_key: host.public_key() };
    let offer_from = |signer: &Identity, client: &ReconnectClient| {
        let LinkOpenV1::Reconnect { query } = client.open() else { panic!("expected a reconnect query") };
        let client_nonce: [u8; 32] = STANDARD.decode(&query.nonce).unwrap().try_into().unwrap();
        let offer = sign_reconnect_offer(&query, &client_nonce, &[5; 32], &room(&binding, COMPANION_ROOM), signer);
        (query, client_nonce, offer)
    };

    let stranger = ReconnectClient::new(pin.clone(), PHONE_REF, HOST_KEY, PHONE_KEY);
    let (_, _, forged) = offer_from(&Identity::new(), &stranger);
    assert!(stranger.join(&LinkOfferV1::Reconnect { offer: forged }, &phone(), &me).is_err());

    let client = ReconnectClient::new(pin.clone(), PHONE_REF, HOST_KEY, PHONE_KEY);
    let (query, client_nonce, offer) = offer_from(&host, &client);
    let pending = client.join(&LinkOfferV1::Reconnect { offer }, &phone(), &me).unwrap();
    let challenge = ReconnectChallenge {
        room_id: COMPANION_ROOM,
        request_id: &query.request_id,
        client_nonce: &client_nonce,
        server_nonce: &[5; 32],
        responder_transport_key: &binding,
    };
    let digest = verify_reconnect_join(&challenge, &pending.request, &me.public_key()).unwrap();
    let response = JoinRoomResponse {
        device_name: "Mac".into(),
        expires_at: 0,
        transport_public_key: binding.clone(),
        host_ref: Some(HOST_REF.into()),
        auth: Some(reconnect_ack(&digest, &host)),
    };
    let linked = pending.finish(&LinkJoinedV1::Joined { response }).unwrap();
    assert_eq!(linked.pin, pin);
    assert_eq!(linked.session_pair, session_pair(&digest));
}

#[test]
fn link_messages_keep_their_wire_shape() {
    let call = serde_json::to_value(LinkCallV1 { id: 7, call: CallV1::Nonce }).unwrap();
    assert_eq!(call, serde_json::json!({ "id": 7, "call": { "call": "nonce" } }));
    let reply = HostFrameV1::Reply { id: 7, outcome: OutcomeV1::Ok { value: serde_json::json!({ "nonce": "n" }) } };
    assert_eq!(
        serde_json::to_value(reply).unwrap(),
        serde_json::json!({ "frame": "reply", "id": 7, "outcome": { "status": "ok", "value": { "nonce": "n" } } })
    );
    let event = HostFrameV1::Event { event: LinkEventV1::AttentionChanged { version: "attention:1".into() } };
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        serde_json::json!({ "frame": "event", "event": { "kind": "attention_changed", "version": "attention:1" } })
    );
    let refused = serde_json::to_value(LinkOfferV1::Refused(LinkRefusalV1::not_proved())).unwrap();
    assert_eq!(refused["type"], "refused");
    assert_eq!(refused["code"], "companion_link_not_proved");
}

/// A transfer frame carries at most one chunk of real bytes, under a valid
/// transfer id, and nothing else: a frame that fits the link fits the rule.
#[test]
fn transfer_frames_carry_one_bounded_chunk() {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let chunk = |id: &str, bytes: &[u8]| ChunkV1 { transfer_id: id.into(), offset: 0, bytes: STANDARD.encode(bytes) };
    let full = vec![7u8; TRANSFER_CHUNK_BYTES];
    assert_eq!(chunk("t-1", &full).decoded().unwrap().len(), TRANSFER_CHUNK_BYTES);
    assert!(chunk("t-1", &vec![7u8; TRANSFER_CHUNK_BYTES + 1]).decoded().is_none(), "one byte too many");
    assert!(chunk("t-1", b"").decoded().is_none(), "empty");
    assert!(chunk("has space", b"x").decoded().is_none(), "a bad transfer id");
    let malformed = ChunkV1 { transfer_id: "t-1".into(), offset: 0, bytes: "not base64!".into() };
    assert!(malformed.decoded().is_none());

    // A full chunk, framed as a call, fits a link frame.
    let call = LinkCallV1 { id: u64::MAX, call: CallV1::Upload(chunk("t-1", &full)) };
    assert!(serde_json::to_vec(&call).unwrap().len() < MAX_LINK_FRAME_BYTES);
    let wire = serde_json::to_value(&call).unwrap();
    assert_eq!(wire["call"]["call"], "upload");
    let mut extra = wire.clone();
    extra["call"]["args"]["path"] = "/etc".into();
    assert!(serde_json::from_value::<LinkCallV1>(extra).is_err(), "an extra field is refused");
    let download = serde_json::to_value(CallV1::Download(ChunkAtV1 { transfer_id: "t-1".into(), offset: 9 })).unwrap();
    assert_eq!(download, serde_json::json!({ "call": "download", "args": { "transferId": "t-1", "offset": 9 } }));
}
