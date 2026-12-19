//! The joiner's side of each exchange against a Host built from the same
//! helpers the desktop Host uses. These run on every platform the phone
//! targets (`cargo test --target aarch64-apple-ios-sim`, run in a simulator).

use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use spake2::{Ed25519Group, Password, Spake2};

use crate::pairing::*;
use crate::transcript::{sign_bridge_transcript, verify_bridge_transcript, TranscriptSigner};
use crate::wire::*;

struct TestIdentity(Ed25519KeyPair);

impl TestIdentity {
    fn new() -> Self {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Self(Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap())
    }
}

impl TranscriptSigner for TestIdentity {
    fn public_key(&self) -> [u8; 32] {
        self.0.public_key().as_ref().try_into().unwrap()
    }
    fn sign_bridge_transcript(&self, purpose: &str, digest: &[u8; 32]) -> [u8; 64] {
        sign_bridge_transcript(&self.0, purpose, digest)
    }
}

const HOST_REF: &str = "host:v1:1111111111111111111111111111111111111111111111111111111111111111";
const JOINER_REF: &str = "host:v1:2222222222222222222222222222222222222222222222222222222222222222";
const TRANSPORT_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

/// A Host answering one query with one code, as the desktop does.
struct TestHost {
    identity: TestIdentity,
    offer_digest: [u8; 32],
    keys: PairingKeys,
}

fn host_offer(query: &PairQuery, code: &str, carrier: Option<&str>) -> (PairOffer, TestHost) {
    let identity = TestIdentity::new();
    let msg_a = STANDARD.decode(&query.pake).unwrap();
    let (id_a, id_b) = spake_ids();
    let (spake, msg_b) = Spake2::<Ed25519Group>::start_b(&Password::new(code.as_bytes()), &id_a, &id_b);
    let keys = pairing_keys(&spake.finish(&msg_a).unwrap());
    let device_public_key = identity.public_key();
    let offer_digest = pair_offer_digest(
        &query.request_id, &msg_a, &msg_b, "room-1", 4242, 1_900_000_000, TRANSPORT_KEY,
        "Desk", HOST_REF, &device_public_key, carrier,
    );
    let offer = PairOffer {
        kind: "pair_offer".into(),
        protocol: PROTOCOL.into(),
        request_id: query.request_id.clone(),
        pake: STANDARD.encode(&msg_b),
        room_id: "room-1".into(),
        port: 4242,
        expires_at: 1_900_000_000,
        transport_public_key: TRANSPORT_KEY.into(),
        device_name: "Desk".into(),
        host_ref: HOST_REF.into(),
        device_public_key: STANDARD.encode(device_public_key),
        confirm: mac(&keys.host, &offer_digest).to_hex().to_string(),
        carrier: carrier.map(str::to_owned),
    };
    (offer, TestHost { identity, offer_digest, keys })
}

fn join_request() -> JoinRoomRequest {
    JoinRoomRequest {
        port: 0,
        device_name: "Phone".into(),
        transport_public_key: TRANSPORT_KEY.into(),
        host_ref: Some(JOINER_REF.into()),
        auth: None,
    }
}

#[test]
fn the_same_code_pairs_and_another_code_does_not() {
    let mut attempt = PairAttempt::new("31415926");
    let (offer, _) = host_offer(&attempt.query(), "31415926", None);
    assert!(attempt.verify_offer(&offer).is_some());

    let mut wrong = PairAttempt::new("27182818");
    let (offer, _) = host_offer(&wrong.query(), "31415926", None);
    assert!(wrong.verify_offer(&offer).is_none());
}

#[test]
fn a_ticketed_pairing_keeps_only_the_offer_bound_to_the_dialled_host() {
    let mut attempt = PairAttempt::over_carrier("11112222", "hostkey", "phonekey");
    let query = attempt.query();
    let (unbound, _) = host_offer(&query, "11112222", None);
    assert!(attempt.verify_offer(&unbound).is_none());
    let (stand_in, _) = host_offer(&query, "11112222", Some("otherkey|phonekey"));
    assert!(attempt.verify_offer(&stand_in).is_none());
    let (bound, _) = host_offer(&query, "11112222", Some("hostkey|phonekey"));
    assert!(attempt.verify_offer(&bound).is_some());
}

#[test]
fn an_attempt_stops_after_its_offer_budget() {
    let mut attempt = PairAttempt::new("12345678");
    let query = attempt.query();
    for _ in 0..MAX_OFFERS_PER_ATTEMPT {
        let (forged, _) = host_offer(&query, "00000000", None);
        assert!(attempt.verify_offer(&forged).is_none());
    }
    let (genuine, _) = host_offer(&query, "12345678", None);
    assert!(attempt.verify_offer(&genuine).is_none(), "a spent attempt checks nothing more");
}

#[test]
fn join_and_acknowledgement_prove_both_devices() {
    let phone = TestIdentity::new();
    let mut attempt = PairAttempt::new("55554444");
    let (offer, host) = host_offer(&attempt.query(), "55554444", None);
    let verified = attempt.verify_offer(&offer).unwrap();
    let mut request = join_request();
    let join_digest = verified.authenticate_join(&phone, &mut request);

    // What the Host checks: the joiner's device signature and code tag.
    let Some(JoinAuth::Pair { device_public_key, signature, confirm, .. }) = request.auth.clone() else {
        panic!("a pairing join carries pairing proof");
    };
    let device_key: [u8; 32] = STANDARD.decode(device_public_key).unwrap().try_into().unwrap();
    assert_eq!(join_digest, pair_join_digest(&host.offer_digest, &request, &device_key));
    assert!(verify_bridge_transcript(&device_key, SIGN_PAIR_JOINER, &join_digest, &STANDARD.decode(signature).unwrap()));
    assert!(mac_matches(&host.keys.joiner, &join_digest, &confirm));

    let ack = JoinAck {
        signature: STANDARD.encode(host.identity.sign_bridge_transcript(SIGN_PAIR_HOST, &join_digest)),
        confirm: Some(mac(&host.keys.host, &pair_ack_digest(&join_digest)).to_hex().to_string()),
    };
    let response = JoinRoomResponse {
        device_name: "Desk".into(),
        expires_at: 1_900_000_000,
        transport_public_key: TRANSPORT_KEY.into(),
        host_ref: Some(HOST_REF.into()),
        auth: Some(ack.clone()),
    };
    assert_eq!(verified.verify_ack(&join_digest, &response), Ok(()));

    let mut wrong_host = response.clone();
    wrong_host.host_ref = Some(JOINER_REF.into());
    assert_eq!(verified.verify_ack(&join_digest, &wrong_host), Err(REFUSED));
    let mut no_tag = response;
    no_tag.auth = Some(JoinAck { confirm: None, ..ack });
    assert_eq!(verified.verify_ack(&join_digest, &no_tag), Err(REFUSED));
}

#[test]
fn reconnect_needs_the_pinned_device_key() {
    let host = TestIdentity::new();
    let pin = BridgePeerPin { peer_host_ref: HOST_REF.into(), peer_device_public_key: host.public_key() };
    let attempt = ReconnectAttempt::new("room-1", JOINER_REF, pin);
    let query = attempt.query();
    let client_nonce: [u8; 32] = STANDARD.decode(&query.nonce).unwrap().try_into().unwrap();
    let server_nonce = [7u8; 32];
    let digest = reconnect_offer_digest(
        &query.request_id, "room-1", &client_nonce, &server_nonce, 4242, 1_900_000_000,
        TRANSPORT_KEY, "Desk", HOST_REF, JOINER_REF,
    );
    let offer = |signer: &TestIdentity| ReconnectOffer {
        kind: "reconnect_offer".into(),
        protocol: PROTOCOL.into(),
        request_id: query.request_id.clone(),
        room_id: "room-1".into(),
        port: 4242,
        expires_at: 1_900_000_000,
        transport_public_key: TRANSPORT_KEY.into(),
        device_name: "Desk".into(),
        host_ref: HOST_REF.into(),
        server_nonce: STANDARD.encode(server_nonce),
        signature: STANDARD.encode(signer.sign_bridge_transcript(SIGN_RECONNECT_OFFER, &digest)),
    };
    assert!(attempt.verify_offer(&offer(&TestIdentity::new())).is_none(), "another key is not the pinned device");
    assert!(attempt.verify_offer(&offer(&host)).is_some());
}

#[test]
fn transcript_signatures_do_not_cross_purposes() {
    let identity = TestIdentity::new();
    let digest = [3u8; 32];
    let signature = identity.sign_bridge_transcript(SIGN_PAIR_JOINER, &digest);
    assert!(verify_bridge_transcript(&identity.public_key(), SIGN_PAIR_JOINER, &digest, &signature));
    assert!(!verify_bridge_transcript(&identity.public_key(), SIGN_PAIR_HOST, &digest, &signature));
}

fn card() -> CarrierCardV1 {
    CarrierCardV1 {
        schema_version: CARD_SCHEMA.into(),
        carrier: "iroh".into(),
        endpoint_id: "abc123".into(),
        relay_url: Some("https://relay.example/".into()),
        direct_addrs: vec!["192.0.2.1:4433".into()],
    }
}

#[test]
fn a_ticket_survives_being_copied_and_refuses_what_is_not_one() {
    let ticket = PairTicketV1 { schema_version: TICKET_SCHEMA.into(), ticket: "abcDEF123".into(), card: card() };
    let text = encode_ticket(&ticket).unwrap();
    assert!(text.starts_with(TICKET_PREFIX));
    assert_eq!(parse_pair_ticket(&format!("  {text}\n"), &["iroh"]).unwrap(), ticket);
    assert!(parse_pair_ticket(&text, &["memory"]).is_err(), "a carrier this build cannot dial");
    assert!(parse_pair_ticket("maris-pair:!!", &["iroh"]).is_err());
    assert!(parse_pair_ticket("hello", &["iroh"]).is_err());
}

#[test]
fn a_scan_carries_the_code_after_the_ticket_and_a_pasted_ticket_carries_none() {
    let ticket = PairTicketV1 { schema_version: TICKET_SCHEMA.into(), ticket: "abcDEF123".into(), card: card() };
    let text = encode_ticket(&ticket).unwrap();
    let scanned = encode_scan(&text, "24681357");
    assert_eq!(split_scan(&format!(" {scanned}\n")), (text.as_str(), Some("24681357")));
    let (scanned_ticket, _) = split_scan(&scanned);
    assert_eq!(parse_pair_ticket(scanned_ticket, &["iroh"]).unwrap(), ticket);
    assert_eq!(split_scan(&format!("{text}\n")), (text.as_str(), None));
    assert_eq!(split_scan(&format!("{text}#  ")), (text.as_str(), None), "an empty code is no code");
    assert!(parse_pair_ticket(&scanned, &["iroh"]).is_err(), "the scan as a whole is not a ticket");
}

#[test]
fn cards_are_checked_before_anything_dials_them() {
    assert_eq!(validate_card(&card(), &["iroh"]), Ok(()));
    let mut plain_relay = card();
    plain_relay.relay_url = Some("http://relay.example/".into());
    assert!(validate_card(&plain_relay, &["iroh"]).is_err());
    let mut bad_addr = card();
    bad_addr.direct_addrs = vec!["not an address".into()];
    assert!(validate_card(&bad_addr, &["iroh"]).is_err());
}

#[test]
fn a_tunnel_header_round_trips_and_refuses_another_protocol() {
    let header = TunnelHeaderV1::new(TunnelKind::Pair, "ticket-1");
    let framed = header.encode().unwrap();
    let length = TunnelHeaderV1::check_length([framed[0], framed[1]]).unwrap();
    assert_eq!(TunnelHeaderV1::decode(&framed[2..2 + length]).unwrap(), header);
    assert!(TunnelHeaderV1::check_length([0, 0]).is_err());
    let mut other = header;
    other.protocol = "something-else".into();
    assert!(TunnelHeaderV1::decode(&serde_json::to_vec(&other).unwrap()).is_err());
}
