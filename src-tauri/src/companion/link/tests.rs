//! A phone and a Host on the in-memory carrier: the phone runs the shared
//! client (`maris_companion::link`), the Host its production handler. Only
//! the carrier is replaced.

use std::sync::Arc;

use maris_companion::link::{
    CallV1, HostFrameV1, LinkCallV1, LinkEventV1, LinkJoinedV1, LinkOfferV1, LinkRefusalV1, LinkedHostV1, OutcomeV1,
    PairingClient, PhoneV1, ReconnectClient, COMPANION_ROOM,
};
use maris_companion::{
    certificate_message, encode, enrollment_message, CompanionCommandV1, CompanionPublicKey, EnrollmentV1,
    SessionCertificateV1, SessionKeyPair, SESSION_SCHEMA,
};
use maris_link::pairing::BridgePeerPin;
use maris_link::wire::{TunnelHeaderV1, TunnelKind};
use ring::{
    rand::SystemRandom,
    signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING},
};
use tokio::io::AsyncWriteExt;

use super::*;
use crate::{
    companion::GrantCompanionV1,
    connectivity::{memory_carrier::MemoryNetwork, Carrier, CarrierCardV1, CarrierLink, InboundSink},
    device_identity::DeviceIdentity,
    room_control::runtime_pair_tests::bare_host,
};

const HOST_KEY: &str = "host-carrier-key";
const PHONE_KEY: &str = "phone-carrier-key";

/// A phone accepts nothing inbound: only it dials.
struct NoInbound;

impl InboundSink for NoInbound {
    fn admits(&self, _: &str, _: &str) -> bool {
        false
    }
    fn link(&self, _: Arc<dyn CarrierLink>) {}
    fn stream(&self, _: &'static str, _: Arc<dyn CarrierLink>, _: CarrierStream) {}
}

struct TestPhone {
    host_ref: String,
    identity: DeviceIdentity,
    carrier: Arc<dyn Carrier>,
    /// The software stand-in for the hardware Companion key.
    companion_key: EcdsaKeyPair,
    session: SessionKeyPair,
}

fn identity_of(runtime: &AppState) -> DeviceIdentity {
    local_device_identity(runtime).unwrap()
}

impl TestPhone {
    fn new(root: &std::path::Path, name: &'static str, network: &Arc<MemoryNetwork>, carrier_key: &str) -> Self {
        let runtime = bare_host(root, name);
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        Self {
            host_ref: runtime.local_host_ref.as_str().to_owned(),
            identity: identity_of(&runtime),
            carrier: network.carrier(carrier_key, Arc::new(NoInbound)),
            companion_key: EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).unwrap(),
            session: SessionKeyPair::generate().unwrap(),
        }
    }

    fn me(&self) -> PhoneV1<'_> {
        PhoneV1 { host_ref: &self.host_ref, device_name: "Test iPhone", carrier_key: PHONE_KEY }
    }

    async fn stream(&self, card: &CarrierCardV1, bridge_id: &str) -> AppResult<CarrierStream> {
        let link = self.carrier.connect(card).await?;
        let mut stream = link.open_stream().await?;
        stream.writer.write_all(&TunnelHeaderV1::new(TunnelKind::Companion, bridge_id).encode()?).await?;
        Ok(stream)
    }

    async fn pair(&self, ticket: &str, code: &str) -> AppResult<Result<(CarrierStream, LinkedHostV1), LinkRefusalV1>> {
        let ticket = connectivity::parse_pair_ticket(ticket)?;
        let mut stream = self.stream(&ticket.card, &ticket.ticket).await?;
        let mut client = PairingClient::new(code, &ticket.card.endpoint_id, self.me().carrier_key);
        write_frame(&mut stream, &client.open()).await?;
        let offer: LinkOfferV1 = read_frame(&mut stream, HANDSHAKE_TIMEOUT).await?.unwrap();
        let pending = match client.join(&offer, &self.me(), &self.identity) {
            Ok(pending) => pending,
            Err(refusal) => return Ok(Err(refusal)),
        };
        write_frame(&mut stream, &pending.request).await?;
        let joined: LinkJoinedV1 = read_frame(&mut stream, HANDSHAKE_TIMEOUT).await?.unwrap();
        Ok(pending.finish(&joined).map(|linked| (stream, linked)))
    }

    async fn reconnect(
        &self,
        card: &CarrierCardV1,
        pin: &BridgePeerPin,
    ) -> AppResult<Result<(CarrierStream, LinkedHostV1), LinkRefusalV1>> {
        let mut stream = self.stream(card, COMPANION_ROOM).await?;
        let client = ReconnectClient::new(pin.clone(), &self.host_ref, &card.endpoint_id, self.me().carrier_key);
        write_frame(&mut stream, &client.open()).await?;
        let offer: LinkOfferV1 = read_frame(&mut stream, HANDSHAKE_TIMEOUT).await?.unwrap();
        let pending = match client.join(&offer, &self.me(), &self.identity) {
            Ok(pending) => pending,
            Err(refusal) => return Ok(Err(refusal)),
        };
        write_frame(&mut stream, &pending.request).await?;
        let joined: LinkJoinedV1 = read_frame(&mut stream, HANDSHAKE_TIMEOUT).await?.unwrap();
        Ok(pending.finish(&joined).map(|linked| (stream, linked)))
    }

    fn sign(&self, message: &[u8]) -> String {
        encode(self.companion_key.sign(&SystemRandom::new(), message).unwrap().as_ref())
    }

    fn fingerprint(&self) -> String {
        CompanionPublicKey::from_x963(self.companion_key.public_key().as_ref()).unwrap().fingerprint()
    }

    fn enrollment(&self, host_ref: &str, session_pair: &str, nonce: &str) -> EnrollmentV1 {
        EnrollmentV1 {
            companion_key: encode(self.companion_key.public_key().as_ref()),
            notification_key: encode(&[1; 32]),
            label: "Test iPhone".into(),
            signature: self.sign(&enrollment_message(host_ref, &self.identity.public_key(), session_pair, nonce)),
        }
    }

    fn session_proof(&self, host_ref: &str, session_pair: &str, nonce: &str) -> maris_companion::SessionProofV1 {
        let now = storage::now_ts();
        let device_key = self.identity.public_key();
        let session_key = self.session.public_key();
        let certificate = SessionCertificateV1 {
            schema: SESSION_SCHEMA.into(),
            phone_device_key: encode(&device_key),
            session_key: encode(&session_key),
            issued_at: now,
            not_after: now + 3600,
            signature: self.sign(&certificate_message(&device_key, &session_key, now, now + 3600)),
        };
        self.session.prove(certificate, host_ref, session_pair, nonce)
    }
}

async fn call(stream: &mut CarrierStream, id: u64, call: CallV1) -> OutcomeV1 {
    write_frame(stream, &LinkCallV1 { id, call }).await.unwrap();
    // Events may come before the reply; the phone reads past them.
    loop {
        match read_frame(stream, HANDSHAKE_TIMEOUT).await.unwrap().unwrap() {
            HostFrameV1::Reply { id: answered, outcome } => {
                assert_eq!(answered, id);
                return outcome;
            }
            HostFrameV1::Event { .. } => continue,
        }
    }
}

async fn next_event(stream: &mut CarrierStream) -> LinkEventV1 {
    match read_frame(stream, HANDSHAKE_TIMEOUT).await.unwrap().unwrap() {
        HostFrameV1::Event { event } => event,
        HostFrameV1::Reply { id, .. } => panic!("an unasked reply {id}"),
    }
}

fn value(outcome: OutcomeV1) -> serde_json::Value {
    match outcome {
        OutcomeV1::Ok { value } => value,
        OutcomeV1::Refused { code, message } => panic!("refused: {code}: {message}"),
    }
}

/// The refusal a link attempt ended with.
fn refused<T>(attempt: Result<T, LinkRefusalV1>) -> LinkRefusalV1 {
    match attempt {
        Ok(_) => panic!("the link was proved"),
        Err(refusal) => refusal,
    }
}

fn refusal_code(outcome: OutcomeV1) -> String {
    match outcome {
        OutcomeV1::Refused { code, .. } => code,
        OutcomeV1::Ok { value } => panic!("unexpectedly answered: {value}"),
    }
}

fn temp_root() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("maris_companion_link_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    root
}

struct Setup {
    _root: std::path::PathBuf,
    host: Arc<AppState>,
    network: Arc<MemoryNetwork>,
    phone: TestPhone,
}

fn setup() -> Setup {
    let root = temp_root();
    let host = bare_host(&root, "host");
    let network = MemoryNetwork::new();
    connectivity::use_carrier(&host, |sink| network.carrier(HOST_KEY, sink));
    let phone = TestPhone::new(&root, "phone", &network, PHONE_KEY);
    Setup { _root: root, host, network, phone }
}

/// Pairs, enrolls and grants (the grant as this Host's user gives it), then
/// unlocks the app session. Returns the open link.
async fn granted_link(setup: &Setup) -> (CarrierStream, LinkedHostV1, String) {
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let (mut stream, linked) = setup.phone.pair(&pairing.ticket, &pairing.code).await.unwrap().unwrap();
    let host_ref = setup.host.local_host_ref.as_str().to_owned();
    let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"].as_str().unwrap().to_owned();
    let enrollment = setup.phone.enrollment(&host_ref, &linked.session_pair, &nonce);
    let pending = value(call(&mut stream, 2, CallV1::Enroll(enrollment)).await);
    let grant = setup
        .host
        .companion
        .lock()
        .grant(
            &setup.host.paths,
            &GrantCompanionV1 {
                enrollment_id: pending["enrollmentId"].as_str().unwrap().to_owned(),
                expected_fingerprint: setup.phone.fingerprint(),
                step_up_policy: None,
                lapse_days: None,
                understood: true,
            },
            storage::now_ts(),
        )
        .unwrap();
    let nonce = value(call(&mut stream, 3, CallV1::Nonce).await)["nonce"].as_str().unwrap().to_owned();
    let proof = setup.phone.session_proof(&host_ref, &linked.session_pair, &nonce);
    value(call(&mut stream, 4, CallV1::OpenSession(proof)).await);
    (stream, linked, grant.grant_id)
}

#[tokio::test]
async fn a_phone_pairs_with_the_code_and_acts_only_once_granted() {
    let setup = setup();
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let (mut stream, linked) = setup.phone.pair(&pairing.ticket, &pairing.code).await.unwrap().unwrap();
    assert_eq!(linked.pin.peer_host_ref, setup.host.local_host_ref.as_str());
    assert_eq!(linked.pin.peer_device_public_key, identity_of(&setup.host).public_key());
    assert!(!setup.host.companion.lock().pairing_open(storage::now_ts()), "one code pairs one phone");

    // Paired is not granted: an app session cannot open.
    let host_ref = setup.host.local_host_ref.as_str().to_owned();
    let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"].as_str().unwrap().to_owned();
    let proof = setup.phone.session_proof(&host_ref, &linked.session_pair, &nonce);
    assert_eq!(refusal_code(call(&mut stream, 2, CallV1::OpenSession(proof)).await), "companion_grant_inactive");
    drop(stream);

    let (mut stream, linked, _) = {
        // The window closed with the first pairing; the user shows a new code.
        granted_link(&setup).await
    };
    // With the app session open, the Host tells the phone the attention
    // list's version, and the phone reads the same version.
    let LinkEventV1::AttentionChanged { version } = next_event(&mut stream).await;
    let attention = setup.phone.session.sign_request(&linked.session_pair, "attempt-0", None, CompanionCommandV1::Attention, None);
    let read = value(call(&mut stream, 8, CallV1::Request(attention)).await);
    assert_eq!(read["version"], version.as_str());
    assert!(read["items"].as_array().unwrap().is_empty());

    let status = setup.phone.session.sign_request(&linked.session_pair, "attempt-1", None, CompanionCommandV1::HostStatus, None);
    let answer = value(call(&mut stream, 5, CallV1::Request(status.clone())).await);
    assert_eq!(answer["hostRef"], host_ref.as_str());
    assert_eq!(
        refusal_code(call(&mut stream, 6, CallV1::Request(status)).await),
        "companion_attempt_repeated",
        "an attempt is answered once"
    );
    let unwired =
        setup.phone.session.sign_request(&linked.session_pair, "attempt-2", None, CompanionCommandV1::ListShared, None);
    assert_eq!(refusal_code(call(&mut stream, 7, CallV1::Request(unwired)).await), "companion_not_available");
}

#[tokio::test]
async fn a_wrong_code_pairs_nothing() {
    let setup = setup();
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let wrong = if pairing.code == "00000000" { "11111111" } else { "00000000" };
    let refusal = refused(setup.phone.pair(&pairing.ticket, wrong).await.unwrap());
    assert_eq!(refusal, LinkRefusalV1::not_proved());
    assert!(storage::companion_device_by_carrier(&setup.host.paths, "memory", PHONE_KEY).unwrap().is_none());
    // The right code still pairs within the window's budget.
    assert!(setup.phone.pair(&pairing.ticket, &pairing.code).await.unwrap().is_ok());
}

#[tokio::test]
async fn only_the_paired_phone_comes_back() {
    let setup = setup();
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let ticket = connectivity::parse_pair_ticket(&pairing.ticket).unwrap();
    let (first, linked) = setup.phone.pair(&pairing.ticket, &pairing.code).await.unwrap().unwrap();
    drop(first);

    let (_, again) = setup.phone.reconnect(&ticket.card, &linked.pin).await.unwrap().unwrap();
    assert_eq!(again.pin, linked.pin);
    assert_ne!(again.session_pair, linked.session_pair, "each link session has its own name");

    // Another carrier key is refused before any message: nothing pins it and
    // no pairing window is open.
    let root = temp_root();
    let stranger = TestPhone::new(&root, "stranger", &setup.network, "stranger-carrier-key");
    assert!(stranger.reconnect(&ticket.card, &linked.pin).await.is_err());

    // A device that takes over the phone's carrier key without its device
    // key cannot finish the reconnect.
    let impostor = TestPhone::new(&root, "impostor", &setup.network, PHONE_KEY);
    let impostor = TestPhone { host_ref: setup.phone.host_ref.clone(), ..impostor };
    assert_eq!(
        refused(impostor.reconnect(&ticket.card, &linked.pin).await.unwrap()),
        LinkRefusalV1::not_proved()
    );
}

#[tokio::test]
async fn forgetting_the_phone_ends_its_link_and_its_grant() {
    let setup = setup();
    let ticket_card = connectivity::local_card(&setup.host).unwrap();
    let (mut stream, linked, grant_id) = granted_link(&setup).await;
    let status = setup.phone.session.sign_request(&linked.session_pair, "attempt-1", None, CompanionCommandV1::HostStatus, None);
    value(call(&mut stream, 5, CallV1::Request(status)).await);

    let forgotten = setup
        .host
        .companion
        .lock()
        .forget_phone(&setup.host.paths, &setup.phone.host_ref, storage::now_ts())
        .unwrap();
    assert!(forgotten);
    let status = setup.phone.session.sign_request(&linked.session_pair, "attempt-2", None, CompanionCommandV1::HostStatus, None);
    assert_eq!(refusal_code(call(&mut stream, 6, CallV1::Request(status)).await), "companion_link_required");
    assert!(storage::unrevoked_companion_grants(&setup.host.paths).unwrap().iter().all(|grant| grant.grant_id != grant_id));
    assert!(setup.phone.reconnect(&ticket_card, &linked.pin).await.is_err(), "it must pair again");
}

/// The phone gives up its own grant: it ends at once, with its app session,
/// and the phone stays paired, so its user can ask again.
#[tokio::test]
async fn a_phone_can_give_up_its_own_grant() {
    let setup = setup();
    let (mut stream, linked, grant_id) = granted_link(&setup).await;
    let give_up = setup.phone.session.sign_request(&linked.session_pair, "attempt-1", None, CompanionCommandV1::GiveUpGrant, None);
    assert_eq!(value(call(&mut stream, 5, CallV1::Request(give_up)).await)["givenUp"], true);
    assert!(storage::unrevoked_companion_grants(&setup.host.paths).unwrap().iter().all(|grant| grant.grant_id != grant_id));
    let status = setup.phone.session.sign_request(&linked.session_pair, "attempt-2", None, CompanionCommandV1::HostStatus, None);
    assert!(!refusal_code(call(&mut stream, 6, CallV1::Request(status)).await).is_empty(), "nothing more is answered");
    assert!(storage::companion_device_by_carrier(&setup.host.paths, "memory", PHONE_KEY).unwrap().is_some(), "still paired");
}

/// What the user does at the desk, through the same functions the
/// Companions section calls: show a code, see the phone pair and ask, add it
/// after comparing the fingerprint, choose Face ID, Revoke, Forget.
#[tokio::test]
async fn the_desk_shows_the_code_adds_the_phone_and_ends_it() {
    use crate::companion::local;
    let setup = setup();
    let host = &setup.host;
    let empty = local::companions(host).unwrap();
    assert!(empty.pairing.is_none() && empty.waiting.is_empty() && empty.phones.is_empty());

    let shown = local::open_pairing(host).unwrap().pairing.unwrap();
    assert_eq!(shown.code.len(), 8);
    assert!(shown.qr_svg.contains("<svg"), "a QR code to scan");
    assert_eq!(local::companions(host).unwrap().pairing.unwrap().code, shown.code, "shown again until used");
    let (mut stream, linked) = setup.phone.pair(&shown.ticket, &shown.code).await.unwrap().unwrap();

    // Paired: listed and connected, not yet a Companion; the code is gone.
    let view = local::companions(host).unwrap();
    assert!(view.pairing.is_none());
    let phone = &view.phones[0];
    assert!(phone.connected && !phone.signed_in && phone.companion.is_none());
    assert_eq!(phone.device_name, "Test iPhone");

    // It asks to be added; the user compares the fingerprint.
    let host_ref = host.local_host_ref.as_str().to_owned();
    let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"].as_str().unwrap().to_owned();
    value(call(&mut stream, 2, CallV1::Enroll(setup.phone.enrollment(&host_ref, &linked.session_pair, &nonce))).await);
    let waiting = local::companions(host).unwrap().waiting;
    assert_eq!(waiting[0].fingerprint, setup.phone.fingerprint());
    let request = |fingerprint: String, understood: bool| GrantCompanionV1 {
        enrollment_id: waiting[0].enrollment_id.clone(),
        expected_fingerprint: fingerprint,
        step_up_policy: None,
        lapse_days: None,
        understood,
    };
    assert!(local::grant(host, &request("0000-0000".into(), true)).is_err(), "another key is not added");
    assert!(local::grant(host, &request(setup.phone.fingerprint(), false)).is_err(), "consent first");
    let view = local::grant(host, &request(setup.phone.fingerprint(), true)).unwrap();
    assert!(view.waiting.is_empty());
    let companion = view.phones[0].companion.clone().unwrap();
    assert!(companion.step_up_policy.direct && !companion.step_up_policy.decide, "Face ID for Direct by default");

    // Signed in on the phone: shown so.
    let nonce = value(call(&mut stream, 3, CallV1::Nonce).await)["nonce"].as_str().unwrap().to_owned();
    value(call(&mut stream, 4, CallV1::OpenSession(setup.phone.session_proof(&host_ref, &linked.session_pair, &nonce))).await);
    assert!(local::companions(host).unwrap().phones[0].signed_in);

    let all = maris_companion::StepUpPolicyV1 { share: true, decide: true, act: true, direct: true };
    let view = local::set_step_up_policy(host, &companion.grant_id, all).unwrap();
    assert_eq!(view.phones[0].companion.as_ref().unwrap().step_up_policy, all);

    // Revoke: still paired, no longer a Companion, its session ended.
    let view = local::revoke(host, &companion.grant_id).unwrap();
    assert!(view.phones[0].companion.is_none() && !view.phones[0].signed_in);
    let status = setup.phone.session.sign_request(&linked.session_pair, "attempt-1", None, CompanionCommandV1::HostStatus, None);
    refusal_code(call(&mut stream, 5, CallV1::Request(status)).await);

    // Forget: gone, and its link with it.
    assert!(local::forget(host, &view.phones[0].phone_host_ref).unwrap().phones.is_empty());
    assert!(local::forget(host, &view.phones[0].phone_host_ref).is_err());
    assert_eq!(refusal_code(call(&mut stream, 6, CallV1::Nonce).await), "companion_link_required");
}

/// A development bridge for the Companions section, not a test of
/// behaviour: one Host on the in-memory carrier serves its real commands on
/// port 17431 (`tools/ui-bridge`), and the test phone pairs as soon as a
/// code is shown, asks to be added, and signs in once added.
///
///     cargo test --bin pastey companions_over_a_browser_bridge -- --ignored --nocapture
///     npx vite --config tools/ui-bridge/vite.config.mjs
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a development bridge for the frontend"]
async fn companions_over_a_browser_bridge() {
    let setup = setup();
    let _app = crate::ui_bridge::serve(setup.host.clone(), 17431).await;
    eprintln!("Companions bridge: http://localhost:1430/?bridge=17431");
    let host_ref = setup.host.local_host_ref.as_str().to_owned();
    let phone = async {
        let shown = loop {
            if let Some(shown) = crate::companion::local::companions(&setup.host).unwrap().pairing {
                break shown;
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        };
        let (mut stream, linked) = setup.phone.pair(&shown.ticket, &shown.code).await.unwrap().unwrap();
        let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"].as_str().unwrap().to_owned();
        value(call(&mut stream, 2, CallV1::Enroll(setup.phone.enrollment(&host_ref, &linked.session_pair, &nonce))).await);
        eprintln!("The phone asks to be added; its fingerprint is {}", setup.phone.fingerprint());
        let mut id = 3;
        loop {
            let nonce = value(call(&mut stream, id, CallV1::Nonce).await)["nonce"].as_str().unwrap().to_owned();
            let proof = setup.phone.session_proof(&host_ref, &linked.session_pair, &nonce);
            id += 1;
            if let OutcomeV1::Ok { .. } = call(&mut stream, id, CallV1::OpenSession(proof)).await {
                eprintln!("Added: the phone is signed in");
                break;
            }
            id += 1;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        // Keep the link open.
        std::future::pending::<()>().await;
    };
    tokio::select! {
        _ = phone => {}
        _ = crate::ui_bridge::wait_for_stop() => {}
    }
}
