//! A phone and a Host on the in-memory carrier: the phone runs the shared
//! client (`maris_companion::link`), the Host its production handler. Only
//! the carrier is replaced.

use std::sync::Arc;

use maris_companion::link::{
    CallV1, HostFrameV1, LinkCallV1, LinkEventV1, LinkJoinedV1, LinkOfferV1, LinkRefusalV1,
    LinkedHostV1, OutcomeV1, PairingClient, PhoneV1, ReconnectClient, COMPANION_ROOM,
};
use maris_companion::{
    certificate_message, encode, enrollment_message, CompanionCommandV1, CompanionPublicKey,
    EnrollmentV1, SessionCertificateV1, SessionKeyPair, SESSION_SCHEMA,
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
    connectivity::{
        memory_carrier::MemoryNetwork, Carrier, CarrierCardV1, CarrierLink, InboundSink,
    },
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
    fn new(
        root: &std::path::Path,
        name: &'static str,
        network: &Arc<MemoryNetwork>,
        carrier_key: &str,
    ) -> Self {
        let runtime = bare_host(root, name);
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        Self {
            host_ref: runtime.local_host_ref.as_str().to_owned(),
            identity: identity_of(&runtime),
            carrier: network.carrier(carrier_key, Arc::new(NoInbound)),
            companion_key: EcdsaKeyPair::from_pkcs8(
                &ECDSA_P256_SHA256_ASN1_SIGNING,
                pkcs8.as_ref(),
                &rng,
            )
            .unwrap(),
            session: SessionKeyPair::generate().unwrap(),
        }
    }

    fn me(&self) -> PhoneV1<'_> {
        PhoneV1 {
            host_ref: &self.host_ref,
            device_name: "Test iPhone",
            carrier_key: PHONE_KEY,
        }
    }

    async fn stream(&self, card: &CarrierCardV1, bridge_id: &str) -> AppResult<CarrierStream> {
        let link = self.carrier.connect(card).await?;
        let mut stream = link.open_stream().await?;
        stream
            .writer
            .write_all(&TunnelHeaderV1::new(TunnelKind::Companion, bridge_id).encode()?)
            .await?;
        Ok(stream)
    }

    async fn pair(
        &self,
        ticket: &str,
        code: &str,
    ) -> AppResult<Result<(CarrierStream, LinkedHostV1), LinkRefusalV1>> {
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
        let client = ReconnectClient::new(
            pin.clone(),
            &self.host_ref,
            &card.endpoint_id,
            self.me().carrier_key,
        );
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
        encode(
            self.companion_key
                .sign(&SystemRandom::new(), message)
                .unwrap()
                .as_ref(),
        )
    }

    fn fingerprint(&self) -> String {
        CompanionPublicKey::from_x963(self.companion_key.public_key().as_ref())
            .unwrap()
            .fingerprint()
    }

    fn enrollment(&self, host_ref: &str, session_pair: &str, nonce: &str) -> EnrollmentV1 {
        EnrollmentV1 {
            companion_key: encode(self.companion_key.public_key().as_ref()),
            notification_key: encode(&[1; 32]),
            label: "Test iPhone".into(),
            signature: self.sign(&enrollment_message(
                host_ref,
                &self.identity.public_key(),
                session_pair,
                nonce,
            )),
        }
    }

    fn session_proof(
        &self,
        host_ref: &str,
        session_pair: &str,
        nonce: &str,
    ) -> maris_companion::SessionProofV1 {
        let now = storage::now_ts();
        let device_key = self.identity.public_key();
        let session_key = self.session.public_key();
        let certificate = SessionCertificateV1 {
            schema: SESSION_SCHEMA.into(),
            phone_device_key: encode(&device_key),
            session_key: encode(&session_key),
            issued_at: now,
            not_after: now + 3600,
            signature: self.sign(&certificate_message(
                &device_key,
                &session_key,
                now,
                now + 3600,
            )),
        };
        self.session
            .prove(certificate, host_ref, session_pair, nonce)
    }
}

async fn call(stream: &mut CarrierStream, id: u64, call: CallV1) -> OutcomeV1 {
    write_frame(stream, &LinkCallV1 { id, call }).await.unwrap();
    // Events may come before the reply; the phone reads past them.
    loop {
        match read_frame(stream, HANDSHAKE_TIMEOUT)
            .await
            .unwrap()
            .unwrap()
        {
            HostFrameV1::Reply {
                id: answered,
                outcome,
            } => {
                assert_eq!(answered, id);
                return outcome;
            }
            HostFrameV1::Event { .. } => continue,
        }
    }
}

async fn next_event(stream: &mut CarrierStream) -> LinkEventV1 {
    match read_frame(stream, HANDSHAKE_TIMEOUT)
        .await
        .unwrap()
        .unwrap()
    {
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
    Setup {
        _root: root,
        host,
        network,
        phone,
    }
}

/// Pairs, enrolls and grants (the grant as this Host's user gives it), then
/// unlocks the app session. Returns the open link.
async fn granted_link(setup: &Setup) -> (CarrierStream, LinkedHostV1, String) {
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let (mut stream, linked) = setup
        .phone
        .pair(&pairing.ticket, &pairing.code)
        .await
        .unwrap()
        .unwrap();
    let host_ref = setup.host.local_host_ref.as_str().to_owned();
    let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"]
        .as_str()
        .unwrap()
        .to_owned();
    let enrollment = setup
        .phone
        .enrollment(&host_ref, &linked.session_pair, &nonce);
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
    let nonce = value(call(&mut stream, 3, CallV1::Nonce).await)["nonce"]
        .as_str()
        .unwrap()
        .to_owned();
    let proof = setup
        .phone
        .session_proof(&host_ref, &linked.session_pair, &nonce);
    value(call(&mut stream, 4, CallV1::OpenSession(proof)).await);
    (stream, linked, grant.grant_id)
}

#[tokio::test]
async fn a_phone_pairs_with_the_code_and_acts_only_once_granted() {
    let setup = setup();
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let (mut stream, linked) = setup
        .phone
        .pair(&pairing.ticket, &pairing.code)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(linked.pin.peer_host_ref, setup.host.local_host_ref.as_str());
    assert_eq!(
        linked.pin.peer_device_public_key,
        identity_of(&setup.host).public_key()
    );
    assert!(
        !setup.host.companion.lock().pairing_open(storage::now_ts()),
        "one code pairs one phone"
    );

    // Paired is not granted: an app session cannot open.
    let host_ref = setup.host.local_host_ref.as_str().to_owned();
    let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"]
        .as_str()
        .unwrap()
        .to_owned();
    let proof = setup
        .phone
        .session_proof(&host_ref, &linked.session_pair, &nonce);
    assert_eq!(
        refusal_code(call(&mut stream, 2, CallV1::OpenSession(proof)).await),
        "companion_grant_inactive"
    );
    drop(stream);

    let (mut stream, linked, _) = {
        // The window closed with the first pairing; the user shows a new code.
        granted_link(&setup).await
    };
    // With the app session open, the Host tells the phone the attention
    // list's version, and the phone reads the same version.
    let LinkEventV1::AttentionChanged { version } = next_event(&mut stream).await else {
        panic!("the attention list's version comes first");
    };
    let attention = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-0",
        None,
        CompanionCommandV1::Attention,
        None,
    );
    let read = value(call(&mut stream, 8, CallV1::Request(attention)).await);
    assert_eq!(read["version"], version.as_str());
    assert!(read["items"].as_array().unwrap().is_empty());

    let status = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-1",
        None,
        CompanionCommandV1::HostStatus,
        None,
    );
    let answer = value(call(&mut stream, 5, CallV1::Request(status.clone())).await);
    assert_eq!(answer["hostRef"], host_ref.as_str());
    assert_eq!(
        refusal_code(call(&mut stream, 6, CallV1::Request(status)).await),
        "companion_attempt_repeated",
        "an attempt is answered once"
    );
    let shared = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-2",
        None,
        CompanionCommandV1::ListShared,
        None,
    );
    assert!(
        value(call(&mut stream, 7, CallV1::Request(shared)).await)["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_wrong_code_pairs_nothing() {
    let setup = setup();
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let wrong = if pairing.code == "00000000" {
        "11111111"
    } else {
        "00000000"
    };
    let refusal = refused(setup.phone.pair(&pairing.ticket, wrong).await.unwrap());
    assert_eq!(refusal, LinkRefusalV1::not_proved());
    assert!(
        storage::companion_device_by_carrier(&setup.host.paths, "memory", PHONE_KEY)
            .unwrap()
            .is_none()
    );
    // The right code still pairs within the window's budget.
    assert!(setup
        .phone
        .pair(&pairing.ticket, &pairing.code)
        .await
        .unwrap()
        .is_ok());
}

#[tokio::test]
async fn only_the_paired_phone_comes_back() {
    let setup = setup();
    let pairing = open_companion_pairing(&setup.host).unwrap();
    let ticket = connectivity::parse_pair_ticket(&pairing.ticket).unwrap();
    let (first, linked) = setup
        .phone
        .pair(&pairing.ticket, &pairing.code)
        .await
        .unwrap()
        .unwrap();
    drop(first);

    let (_, again) = setup
        .phone
        .reconnect(&ticket.card, &linked.pin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.pin, linked.pin);
    assert_ne!(
        again.session_pair, linked.session_pair,
        "each link session has its own name"
    );

    // Another carrier key is refused before any message: nothing pins it and
    // no pairing window is open.
    let root = temp_root();
    let stranger = TestPhone::new(&root, "stranger", &setup.network, "stranger-carrier-key");
    assert!(stranger.reconnect(&ticket.card, &linked.pin).await.is_err());

    // A device that takes over the phone's carrier key without its device
    // key cannot finish the reconnect.
    let impostor = TestPhone::new(&root, "impostor", &setup.network, PHONE_KEY);
    let impostor = TestPhone {
        host_ref: setup.phone.host_ref.clone(),
        ..impostor
    };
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
    let status = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-1",
        None,
        CompanionCommandV1::HostStatus,
        None,
    );
    value(call(&mut stream, 5, CallV1::Request(status)).await);

    let forgotten = setup
        .host
        .companion
        .lock()
        .forget_phone(&setup.host.paths, &setup.phone.host_ref, storage::now_ts())
        .unwrap();
    assert!(forgotten);
    let status = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-2",
        None,
        CompanionCommandV1::HostStatus,
        None,
    );
    assert_eq!(
        refusal_code(call(&mut stream, 6, CallV1::Request(status)).await),
        "companion_link_required"
    );
    assert!(storage::unrevoked_companion_grants(&setup.host.paths)
        .unwrap()
        .iter()
        .all(|grant| grant.grant_id != grant_id));
    assert!(
        setup
            .phone
            .reconnect(&ticket_card, &linked.pin)
            .await
            .is_err(),
        "it must pair again"
    );
}

/// The phone gives up its own grant: it ends at once, with its app session,
/// and the phone stays paired, so its user can ask again.
#[tokio::test]
async fn a_phone_can_give_up_its_own_grant() {
    let setup = setup();
    let (mut stream, linked, grant_id) = granted_link(&setup).await;
    let give_up = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-1",
        None,
        CompanionCommandV1::GiveUpGrant,
        None,
    );
    assert_eq!(
        value(call(&mut stream, 5, CallV1::Request(give_up)).await)["givenUp"],
        true
    );
    assert!(storage::unrevoked_companion_grants(&setup.host.paths)
        .unwrap()
        .iter()
        .all(|grant| grant.grant_id != grant_id));
    let status = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-2",
        None,
        CompanionCommandV1::HostStatus,
        None,
    );
    assert!(
        !refusal_code(call(&mut stream, 6, CallV1::Request(status)).await).is_empty(),
        "nothing more is answered"
    );
    assert!(
        storage::companion_device_by_carrier(&setup.host.paths, "memory", PHONE_KEY)
            .unwrap()
            .is_some(),
        "still paired"
    );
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
    assert_eq!(
        local::companions(host).unwrap().pairing.unwrap().code,
        shown.code,
        "shown again until used"
    );
    let (mut stream, linked) = setup
        .phone
        .pair(&shown.ticket, &shown.code)
        .await
        .unwrap()
        .unwrap();

    // Paired: listed and connected, not yet a Companion; the code is gone.
    let view = local::companions(host).unwrap();
    assert!(view.pairing.is_none());
    let phone = &view.phones[0];
    assert!(phone.connected && !phone.signed_in && phone.companion.is_none());
    assert_eq!(phone.device_name, "Test iPhone");

    // It asks to be added; the user compares the fingerprint.
    let host_ref = host.local_host_ref.as_str().to_owned();
    let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"]
        .as_str()
        .unwrap()
        .to_owned();
    value(
        call(
            &mut stream,
            2,
            CallV1::Enroll(
                setup
                    .phone
                    .enrollment(&host_ref, &linked.session_pair, &nonce),
            ),
        )
        .await,
    );
    let waiting = local::companions(host).unwrap().waiting;
    assert_eq!(waiting[0].fingerprint, setup.phone.fingerprint());
    let request = |fingerprint: String, understood: bool| GrantCompanionV1 {
        enrollment_id: waiting[0].enrollment_id.clone(),
        expected_fingerprint: fingerprint,
        step_up_policy: None,
        lapse_days: None,
        understood,
    };
    assert!(
        local::grant(host, &request("0000-0000".into(), true)).is_err(),
        "another key is not added"
    );
    assert!(
        local::grant(host, &request(setup.phone.fingerprint(), false)).is_err(),
        "consent first"
    );
    let view = local::grant(host, &request(setup.phone.fingerprint(), true)).unwrap();
    assert!(view.waiting.is_empty());
    let companion = view.phones[0].companion.clone().unwrap();
    assert!(
        companion.step_up_policy.direct && !companion.step_up_policy.decide,
        "Face ID for Direct by default"
    );

    // Signed in on the phone: shown so.
    let nonce = value(call(&mut stream, 3, CallV1::Nonce).await)["nonce"]
        .as_str()
        .unwrap()
        .to_owned();
    value(
        call(
            &mut stream,
            4,
            CallV1::OpenSession(
                setup
                    .phone
                    .session_proof(&host_ref, &linked.session_pair, &nonce),
            ),
        )
        .await,
    );
    assert!(local::companions(host).unwrap().phones[0].signed_in);

    let all = maris_companion::StepUpPolicyV1 {
        share: true,
        decide: true,
        act: true,
        direct: true,
    };
    let view = local::set_step_up_policy(host, &companion.grant_id, all).unwrap();
    assert_eq!(
        view.phones[0].companion.as_ref().unwrap().step_up_policy,
        all
    );

    // Revoke: still paired, no longer a Companion, its session ended.
    let view = local::revoke(host, &companion.grant_id).unwrap();
    assert!(view.phones[0].companion.is_none() && !view.phones[0].signed_in);
    let status = setup.phone.session.sign_request(
        &linked.session_pair,
        "attempt-1",
        None,
        CompanionCommandV1::HostStatus,
        None,
    );
    refusal_code(call(&mut stream, 5, CallV1::Request(status)).await);

    // Forget: gone, and its link with it.
    assert!(local::forget(host, &view.phones[0].phone_host_ref)
        .unwrap()
        .phones
        .is_empty());
    assert!(local::forget(host, &view.phones[0].phone_host_ref).is_err());
    assert_eq!(
        refusal_code(call(&mut stream, 6, CallV1::Nonce).await),
        "companion_link_required"
    );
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
            if let Some(shown) = crate::companion::local::companions(&setup.host)
                .unwrap()
                .pairing
            {
                break shown;
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        };
        let (mut stream, linked) = setup
            .phone
            .pair(&shown.ticket, &shown.code)
            .await
            .unwrap()
            .unwrap();
        let nonce = value(call(&mut stream, 1, CallV1::Nonce).await)["nonce"]
            .as_str()
            .unwrap()
            .to_owned();
        value(
            call(
                &mut stream,
                2,
                CallV1::Enroll(
                    setup
                        .phone
                        .enrollment(&host_ref, &linked.session_pair, &nonce),
                ),
            )
            .await,
        );
        eprintln!(
            "The phone asks to be added; its fingerprint is {}",
            setup.phone.fingerprint()
        );
        let mut id = 3;
        loop {
            let nonce = value(call(&mut stream, id, CallV1::Nonce).await)["nonce"]
                .as_str()
                .unwrap()
                .to_owned();
            let proof = setup
                .phone
                .session_proof(&host_ref, &linked.session_pair, &nonce);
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

/// One signed request on the open link, its attempt id named by `id`.
async fn ask(
    setup: &Setup,
    stream: &mut CarrierStream,
    linked: &LinkedHostV1,
    id: u64,
    command: CompanionCommandV1,
) -> OutcomeV1 {
    let request = setup.phone.session.sign_request(
        &linked.session_pair,
        &format!("share-{id}"),
        None,
        command,
        None,
    );
    call(stream, id, CallV1::Request(request)).await
}

/// Sends `bytes` as the announced upload, one chunk at a time; returns the
/// last answer.
async fn upload(
    stream: &mut CarrierStream,
    first_id: u64,
    transfer_id: &str,
    bytes: &[u8],
) -> OutcomeV1 {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use maris_companion::link::{ChunkV1, TRANSFER_CHUNK_BYTES};
    let mut last = None;
    for (index, chunk) in bytes.chunks(TRANSFER_CHUNK_BYTES).enumerate() {
        let frame = ChunkV1 {
            transfer_id: transfer_id.to_owned(),
            offset: (index * TRANSFER_CHUNK_BYTES) as u64,
            bytes: STANDARD.encode(chunk),
        };
        last = Some(call(stream, first_id + index as u64, CallV1::Upload(frame)).await);
    }
    last.unwrap()
}

/// Sharing on the link, both ways. The phone's text lands here, and on the
/// clipboard when asked. Its file lands in the Inbox folder only whole and
/// matching the digest it signed; a chunk out of order, an unknown transfer
/// or a wrong digest lands nothing. What the desk sends the phone waits
/// here, the phone is told, and it fetches the text and reads the file
/// back byte for byte. Forgetting the phone drops what waited for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_phone_and_the_desk_share_text_and_files_on_the_link() {
    use crate::companion::items;
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use maris_companion::link::{ChunkAtV1, ChunkV1, TRANSFER_CHUNK_BYTES};
    let setup = setup();
    let host = &setup.host;
    let (mut stream, linked, _) = granted_link(&setup).await;
    let phone = storage::list_companion_devices(&host.paths).unwrap()[0]
        .phone_host_ref
        .clone();

    // Text from the phone, onto this computer's clipboard too.
    let shared = value(
        ask(
            &setup,
            &mut stream,
            &linked,
            10,
            CompanionCommandV1::ShareText {
                text: "From the phone".into(),
                copy_to_clipboard: true,
            },
        )
        .await,
    );
    assert_eq!(shared["copied"], true, "{shared}");
    assert_eq!(host.clipboard_for_test(), ["From the phone"]);
    let desk = items::desk_items(host).unwrap();
    assert_eq!(
        (desk[0].text.as_deref(), desk[0].phone_name.as_str()),
        (Some("From the phone"), "Test iPhone")
    );
    assert_eq!(desk[0].item.direction, "from_phone");

    // A file: announced with its digest, then its bytes.
    let bytes: Vec<u8> = (0..300_001u32)
        .map(|index| (index * 7 % 251) as u8)
        .collect();
    let digest = blake3::hash(&bytes).to_hex().to_string();
    let announce = |blake3: &str| CompanionCommandV1::ShareFile {
        name: "Photo.jpg".into(),
        mime_type: "image/jpeg".into(),
        size: bytes.len() as u64,
        blake3: blake3.into(),
        copy_to_clipboard: false,
    };
    let opened = value(ask(&setup, &mut stream, &linked, 11, announce(&digest)).await);
    assert_eq!(opened["chunkBytes"], TRANSFER_CHUNK_BYTES);
    let transfer_id = opened["transferId"].as_str().unwrap().to_owned();
    let stray = ChunkV1 {
        transfer_id: "not-a-transfer".into(),
        offset: 0,
        bytes: STANDARD.encode(b"x"),
    };
    assert_eq!(
        refusal_code(call(&mut stream, 12, CallV1::Upload(stray)).await),
        "companion_transfer_unknown"
    );
    let ahead = ChunkV1 {
        transfer_id: transfer_id.clone(),
        offset: TRANSFER_CHUNK_BYTES as u64,
        bytes: STANDARD.encode(b"x"),
    };
    assert_eq!(
        refusal_code(call(&mut stream, 13, CallV1::Upload(ahead)).await),
        "companion_command_refused"
    );
    let landed = value(upload(&mut stream, 20, &transfer_id, &bytes).await);
    assert_eq!(landed["received"], bytes.len());
    assert_eq!(landed["item"]["blake3"], digest.as_str());
    let file = items::desk_items(host)
        .unwrap()
        .into_iter()
        .find(|item| item.item.kind == "file")
        .unwrap();
    let path = std::path::PathBuf::from(file.path.unwrap());
    assert!(path.starts_with(&host.paths.inbox_dir), "{path:?}");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let again = ChunkV1 {
        transfer_id: transfer_id.clone(),
        offset: 0,
        bytes: STANDARD.encode(&bytes[..10]),
    };
    assert_eq!(
        refusal_code(call(&mut stream, 30, CallV1::Upload(again)).await),
        "companion_transfer_unknown",
        "ended"
    );

    // A file whose bytes do not match what was signed lands nothing.
    let wrong = blake3::hash(b"something else").to_hex().to_string();
    let opened = value(ask(&setup, &mut stream, &linked, 31, announce(&wrong)).await);
    let outcome = upload(
        &mut stream,
        40,
        opened["transferId"].as_str().unwrap(),
        &bytes,
    )
    .await;
    assert_eq!(refusal_code(outcome), "companion_command_refused");
    assert_eq!(
        items::desk_items(host).unwrap().len(),
        2,
        "nothing more landed"
    );

    // An image asked onto the clipboard goes there, as its pixels, once whole;
    // a file that is no PNG or JPEG lands and says why it was not copied.
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let share = |name: &str, mime: &str, bytes: &[u8]| CompanionCommandV1::ShareFile {
        name: name.into(),
        mime_type: mime.into(),
        size: bytes.len() as u64,
        blake3: blake3::hash(bytes).to_hex().to_string(),
        copy_to_clipboard: true,
    };
    let opened = value(
        ask(
            &setup,
            &mut stream,
            &linked,
            32,
            share("Screenshot.png", "image/png", &png),
        )
        .await,
    );
    let landed = value(
        upload(
            &mut stream,
            33,
            opened["transferId"].as_str().unwrap(),
            &png,
        )
        .await,
    );
    assert_eq!(
        (landed["copied"].as_bool(), landed["copyProblem"].is_null()),
        (Some(true), true),
        "{landed}"
    );
    assert_eq!(host.clipboard_for_test(), ["From the phone", "image 3x2"]);
    let opened = value(
        ask(
            &setup,
            &mut stream,
            &linked,
            34,
            share("Data.bin", "image/png", &bytes[..1000]),
        )
        .await,
    );
    let landed = value(
        upload(
            &mut stream,
            35,
            opened["transferId"].as_str().unwrap(),
            &bytes[..1000],
        )
        .await,
    );
    assert_eq!(landed["copied"], false);
    assert!(
        landed["copyProblem"]
            .as_str()
            .unwrap()
            .contains("the file is in the Inbox"),
        "{landed}"
    );
    assert_eq!(host.clipboard_for_test().len(), 2, "nothing more copied");

    // The desk sends the phone text and a file; the phone is told.
    let picked = setup._root.join("Notes.pdf");
    std::fs::write(&picked, &bytes[..200_000]).unwrap();
    items::hold_text(host, &phone, "From the desk").unwrap();
    let held = items::hold_file(host, &phone, &picked).unwrap();
    std::fs::remove_file(&picked).unwrap();
    let listed = value(
        ask(
            &setup,
            &mut stream,
            &linked,
            50,
            CompanionCommandV1::ListShared,
        )
        .await,
    );
    loop {
        if let LinkEventV1::SharedChanged { version } = next_event(&mut stream).await {
            if version == listed["version"] {
                break;
            }
        }
    }
    let waiting: Vec<_> = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["direction"] == "to_phone")
        .cloned()
        .collect();
    assert_eq!(waiting.len(), 2, "{listed}");
    assert!(waiting.iter().all(|item| item["fetchedAt"].is_null()));

    // It fetches the text, then reads the file back.
    let text_id = waiting.iter().find(|item| item["kind"] == "text").unwrap()["itemId"]
        .as_str()
        .unwrap()
        .to_owned();
    let fetched = value(
        ask(
            &setup,
            &mut stream,
            &linked,
            51,
            CompanionCommandV1::FetchShared { item_id: text_id },
        )
        .await,
    );
    assert_eq!(fetched["text"], "From the desk");
    let opened = value(
        ask(
            &setup,
            &mut stream,
            &linked,
            52,
            CompanionCommandV1::FetchShared {
                item_id: held.item.item_id.clone(),
            },
        )
        .await,
    );
    let transfer_id = opened["transferId"].as_str().unwrap().to_owned();
    let mut read = Vec::new();
    for id in 53.. {
        let part = value(
            call(
                &mut stream,
                id,
                CallV1::Download(ChunkAtV1 {
                    transfer_id: transfer_id.clone(),
                    offset: read.len() as u64,
                }),
            )
            .await,
        );
        read.extend(STANDARD.decode(part["bytes"].as_str().unwrap()).unwrap());
        if part["done"] == true {
            break;
        }
    }
    assert_eq!(read, &bytes[..200_000]);
    assert_eq!(blake3::hash(&read).to_hex().as_str(), held.item.blake3);
    let past = ChunkAtV1 {
        transfer_id,
        offset: 0,
    };
    assert_eq!(
        refusal_code(call(&mut stream, 70, CallV1::Download(past)).await),
        "companion_transfer_unknown"
    );
    let listed = value(
        ask(
            &setup,
            &mut stream,
            &linked,
            71,
            CompanionCommandV1::ListShared,
        )
        .await,
    );
    assert!(listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["direction"] == "to_phone")
        .all(|item| item["fetchedAt"].is_i64()));

    // Forgotten, the phone has nothing waiting; what it sent stays.
    crate::companion::local::forget(host, &phone).unwrap();
    let left = items::desk_items(host).unwrap();
    assert!(left.iter().all(|item| item.item.direction == "from_phone") && left.len() == 4);
    assert!(!host
        .paths
        .app_data_dir
        .join("companion-outbox")
        .join(&held.item.item_id)
        .exists());
}

/// A relay on this machine that records what it is asked to send, and
/// says a token is gone for the capability `gone`.
async fn fake_relay() -> (
    String,
    Arc<parking_lot::Mutex<Vec<maris_companion::push::RelaySendV1>>>,
) {
    use axum::{routing::post, Json, Router};
    use maris_companion::push::{RelayAnswerV1, RelaySendV1};
    let received: Arc<parking_lot::Mutex<Vec<RelaySendV1>>> = Arc::default();
    let recorded = received.clone();
    let router = Router::new().route(
        "/v1/send",
        post(move |Json(send): Json<RelaySendV1>| {
            let recorded = recorded.clone();
            async move {
                let gone = send.send_capability == "gone";
                recorded.lock().push(send);
                Json(RelayAnswerV1 { sent: !gone, gone })
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (format!("http://{address}"), received)
}

/// Push, end to end on this side of the relay. The phone turns it on with a
/// target the Host checks; nothing is told while its app session is open,
/// nor what waited before; each new item is told once, sealed so only the
/// phone's key opens it, at most six a minute; a relay saying the token is
/// gone ends the target, and so does Revoke.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_closed_phone_is_told_once_per_item_through_its_relay() {
    use crate::companion::{items, push};
    use maris_companion::push::{new_notification_key, open_notice, PushTargetV1};
    let setup = setup();
    let host = &setup.host;
    let (relay_url, received) = fake_relay().await;
    let (mut stream, linked, grant_id) = granted_link(&setup).await;
    let phone = storage::list_companion_devices(&host.paths).unwrap()[0]
        .phone_host_ref
        .clone();
    let key = new_notification_key();
    let target = |url: &str, capability: &str| PushTargetV1 {
        relay_url: url.into(),
        send_capability: capability.into(),
        notification_key: key.clone(),
    };

    // Only a secure relay, or one on this machine.
    let insecure = CompanionCommandV1::SetPush {
        push: Some(target("http://push.example.org", "cap")),
    };
    assert!(!refusal_code(ask(&setup, &mut stream, &linked, 100, insecure).await).is_empty());
    let on = CompanionCommandV1::SetPush {
        push: Some(target(&relay_url, "cap")),
    };
    assert_eq!(
        value(ask(&setup, &mut stream, &linked, 101, on).await)["push"],
        true
    );
    let view = crate::companion::local::companions(host).unwrap();
    assert_eq!(
        view.phones[0].push_relay.as_deref(),
        Some(relay_url.trim_start_matches("http://"))
    );

    // While the app is open, the link tells it; no push.
    items::hold_text(host, &phone, "Waiting before").unwrap();
    assert!(push::due(host, storage::now_ts()).is_empty());
    drop(stream);
    for _ in 0..100 {
        if !host
            .companion
            .lock()
            .phone_session_open(&phone, storage::now_ts())
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // Closed: what waited while it was open is not told; what comes as it
    // leaves, before the sender looks again, is; so is what comes next, once.
    let leaving = items::hold_text(host, &phone, "As it leaves").unwrap();
    let due = push::due(host, storage::now_ts());
    assert_eq!(due.len(), 1, "what waited is not told");
    assert_eq!(
        open_notice(&key, &due[0].send.sealed_notice)
            .unwrap()
            .item_id,
        format!("shared:{}", leaving.item.item_id)
    );
    let held = items::hold_text(host, &phone, "For later").unwrap();
    let due = push::due(host, storage::now_ts());
    assert_eq!(due.len(), 1);
    let client = reqwest::Client::new();
    for outgoing in due {
        assert!(push::send(host, &client, outgoing).await.unwrap().sent);
    }
    assert!(push::due(host, storage::now_ts()).is_empty(), "told once");
    let sent = received.lock()[0].clone();
    assert_eq!(sent.send_capability, "cap");
    assert!(!sent.sealed_notice.contains("shared"), "sealed");
    let notice = open_notice(&key, &sent.sealed_notice).unwrap();
    assert_eq!(
        (notice.kind.as_str(), notice.item_id.as_str()),
        ("shared", format!("shared:{}", held.item.item_id).as_str())
    );
    assert_eq!(notice.host_ref, host.local_host_ref.as_str());
    assert_eq!(
        sent.collapse_id,
        maris_companion::push::collapse_id(host.local_host_ref.as_str(), &notice.item_id)
    );

    // A burst: six this minute, the rest the next.
    for index in 0..8 {
        items::hold_text(host, &phone, &format!("Burst {index}")).unwrap();
    }
    let now = storage::now_ts();
    assert_eq!(
        push::due(host, now).len(),
        4,
        "two of the six went a moment ago"
    );
    assert!(push::due(host, now).is_empty());
    assert_eq!(push::due(host, now + 61).len(), 4);

    // The relay says the token is gone: the target ends.
    push::set(host, &grant_id, Some(&target(&relay_url, "gone"))).unwrap();
    assert!(
        push::due(host, storage::now_ts()).is_empty(),
        "a new target starts from what waits"
    );
    items::hold_text(host, &phone, "Nobody hears this").unwrap();
    for outgoing in push::due(host, storage::now_ts()) {
        assert!(push::send(host, &client, outgoing).await.unwrap().gone);
    }
    assert!(storage::companion_push_targets(&host.paths)
        .unwrap()
        .is_empty());
    assert!(crate::companion::local::companions(host).unwrap().phones[0]
        .push_relay
        .is_none());

    // Revoked, it is told nothing more.
    push::set(host, &grant_id, Some(&target(&relay_url, "cap"))).unwrap();
    crate::companion::local::revoke(host, &grant_id).unwrap();
    assert!(storage::companion_push_targets(&host.paths)
        .unwrap()
        .is_empty());
}

mod phone_core;
