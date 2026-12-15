use ring::{
    rand::SystemRandom,
    signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING},
};

use super::*;

/// A software stand-in for the phone's hardware Companion key: same curve,
/// same DER signatures as the Secure Enclave and StrongBox produce.
struct TestCompanionKey(EcdsaKeyPair);

impl TestCompanionKey {
    fn new() -> Self {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        Self(EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).unwrap())
    }

    fn public(&self) -> CompanionPublicKey {
        CompanionPublicKey::from_x963(self.0.public_key().as_ref()).unwrap()
    }

    fn sign(&self, message: &[u8]) -> String {
        encode(self.0.sign(&SystemRandom::new(), message).unwrap().as_ref())
    }
}

const HOST: &str = "host-mac";
const PAIR: &str = "session-pair-1";
const NONCE: &str = "nonce-1";
const NOW: i64 = 1_800_000_000;
const PHONE: [u8; 32] = [7; 32];

fn certificate(key: &TestCompanionKey, session: &SessionKeyPair, issued_at: i64, not_after: i64) -> SessionCertificateV1 {
    SessionCertificateV1 {
        schema: SESSION_SCHEMA.into(),
        phone_device_key: encode(&PHONE),
        session_key: encode(&session.public_key()),
        issued_at,
        not_after,
        signature: key.sign(&certificate_message(&PHONE, &session.public_key(), issued_at, not_after)),
    }
}

fn context<'a>(key: &'a CompanionPublicKey) -> SessionContext<'a> {
    SessionContext { companion_key: key, phone_device_key: &PHONE, host_ref: HOST, session_pair: PAIR, host_nonce: NONCE, now: NOW }
}

fn open(key: &TestCompanionKey, session: &SessionKeyPair) -> VerifiedSessionV1 {
    let proof = session.prove(certificate(key, session, NOW, NOW + 3600), HOST, PAIR, NONCE);
    verify_session(&proof, &context(&key.public())).unwrap()
}

/// Recorded on 2026-12-14 from CryptoKit `SecureEnclave.P256.Signing` on an
/// Apple-silicon Mac (macOS 26): `x963Representation` and the signature's
/// `derRepresentation`. It is the same encoding the phone's key will send.
#[test]
fn a_secure_enclave_signature_verifies() {
    let key = CompanionPublicKey::from_x963(&hex("0459e4b52f87bb01ec88eadc87bd9254a38300181b3008f667b0e5c151ad96d3121cc275bb49eef6a9ae92985bb200bd39b7a4e1d64424c014c8efa89c6c4418f4")).unwrap();
    let message = hex("6d617269732d636f6d70616e696f6e2d73657373696f6e2d76310074657374");
    let signature = hex("3045022100e87f83e6f6f17f88b6afec76e9faf9e117556067997b62effbcbe1dfbce78d30022002b80f4d58100ca7407c247699fb9b0404ee3715b8ed4e48e8f09ce0b09df0d1");
    key.verify(&message, &signature).unwrap();
    let mut changed = message.clone();
    changed[0] ^= 1;
    assert!(key.verify(&changed, &signature).is_err());
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap()).collect()
}

#[test]
fn keys_must_be_uncompressed_p256_points() {
    assert_eq!(CompanionPublicKey::from_x963(&[4; 33]), Err(CompanionErrorV1::MalformedKey));
    let mut compressed = [0u8; 65];
    compressed[0] = 0x02;
    assert_eq!(CompanionPublicKey::from_x963(&compressed), Err(CompanionErrorV1::MalformedKey));
    // A well-formed prefix on a point not on the curve fails at verification.
    let mut off_curve = [1u8; 65];
    off_curve[0] = 0x04;
    let key = CompanionPublicKey::from_x963(&off_curve).unwrap();
    assert!(key.verify(b"x", &[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01]).is_err());
    assert_eq!(TestCompanionKey::new().public().fingerprint().len(), 24);
}

#[test]
fn enrollment_proves_the_key_on_this_link_session() {
    let key = TestCompanionKey::new();
    let enrollment = EnrollmentV1 {
        companion_key: key.public().to_base64(),
        notification_key: encode(&[3; 32]),
        label: "Xiyuan's iPhone".into(),
        signature: key.sign(&enrollment_message(HOST, &PHONE, PAIR, NONCE)),
    };
    let verified = verify_enrollment(&enrollment, HOST, &PHONE, PAIR, NONCE).unwrap();
    assert_eq!(verified.companion_key, key.public());
    assert_eq!(verified.label, "Xiyuan's iPhone");
    // Another session, Host, nonce or device: refused.
    assert!(verify_enrollment(&enrollment, HOST, &PHONE, "session-pair-2", NONCE).is_err());
    assert!(verify_enrollment(&enrollment, "host-pc", &PHONE, PAIR, NONCE).is_err());
    assert!(verify_enrollment(&enrollment, HOST, &PHONE, PAIR, "nonce-2").is_err());
    assert!(verify_enrollment(&enrollment, HOST, &[8; 32], PAIR, NONCE).is_err());
    let unlabelled = EnrollmentV1 { label: "\u{7}".into(), ..enrollment };
    assert_eq!(verify_enrollment(&unlabelled, HOST, &PHONE, PAIR, NONCE).unwrap().label, "Phone");
}

#[test]
fn one_certificate_opens_the_app_session_on_each_link_session() {
    let key = TestCompanionKey::new();
    let session = SessionKeyPair::generate().unwrap();
    let certificate = certificate(&key, &session, NOW, NOW + 3600);
    let public = key.public();
    let on_mac = session.prove(certificate.clone(), HOST, PAIR, NONCE);
    let verified = verify_session(&on_mac, &context(&public)).unwrap();
    assert_eq!(verified.session_key, session.public_key());
    assert_eq!(verified.not_after, NOW + 3600);
    // The same certificate, proved on the PC's link session.
    let on_pc = session.prove(certificate, "host-pc", "session-pair-pc", "nonce-pc");
    let pc = SessionContext { host_ref: "host-pc", session_pair: "session-pair-pc", host_nonce: "nonce-pc", ..context(&public) };
    verify_session(&on_pc, &pc).unwrap();
    // A proof replayed into another link session or Host is refused.
    let moved = SessionContext { session_pair: "session-pair-2", ..context(&public) };
    assert_eq!(verify_session(&on_mac, &moved), Err(CompanionErrorV1::SessionProofInvalid));
    let other_nonce = SessionContext { host_nonce: "nonce-2", ..context(&public) };
    assert_eq!(verify_session(&on_mac, &other_nonce), Err(CompanionErrorV1::SessionProofInvalid));
}

#[test]
fn the_host_bounds_the_app_session_whatever_the_certificate_says() {
    let key = TestCompanionKey::new();
    let session = SessionKeyPair::generate().unwrap();
    let public = key.public();
    let long = session.prove(certificate(&key, &session, NOW, NOW + 30 * 24 * 3600), HOST, PAIR, NONCE);
    assert_eq!(verify_session(&long, &context(&public)).unwrap().not_after, NOW + MAX_SESSION_SECONDS);
    let ended = session.prove(certificate(&key, &session, NOW - 7200, NOW - 1), HOST, PAIR, NONCE);
    assert_eq!(verify_session(&ended, &context(&public)), Err(CompanionErrorV1::CertificateExpired));
    let stale = session.prove(certificate(&key, &session, NOW - MAX_SESSION_SECONDS - 10, NOW + 3600), HOST, PAIR, NONCE);
    assert_eq!(verify_session(&stale, &context(&public)), Err(CompanionErrorV1::CertificateExpired));
    let future = session.prove(certificate(&key, &session, NOW + 3600, NOW + 7200), HOST, PAIR, NONCE);
    assert_eq!(verify_session(&future, &context(&public)), Err(CompanionErrorV1::CertificateInvalid));
}

#[test]
fn a_certificate_from_another_key_or_for_another_phone_is_refused() {
    let key = TestCompanionKey::new();
    let session = SessionKeyPair::generate().unwrap();
    let proof = session.prove(certificate(&key, &session, NOW, NOW + 3600), HOST, PAIR, NONCE);
    let stranger = TestCompanionKey::new().public();
    assert_eq!(verify_session(&proof, &context(&stranger)), Err(CompanionErrorV1::CertificateInvalid));
    let public = key.public();
    let other_phone = SessionContext { phone_device_key: &[9; 32], ..context(&public) };
    assert_eq!(verify_session(&proof, &other_phone), Err(CompanionErrorV1::CertificateInvalid));
    // A certificate whose session key was swapped no longer verifies.
    let thief = SessionKeyPair::generate().unwrap();
    let mut swapped = certificate(&key, &session, NOW, NOW + 3600);
    swapped.session_key = encode(&thief.public_key());
    let proof = thief.prove(swapped, HOST, PAIR, NONCE);
    assert_eq!(verify_session(&proof, &context(&public)), Err(CompanionErrorV1::CertificateInvalid));
}

#[test]
fn every_request_is_signed_for_its_link_session_and_exact_command() {
    let key = TestCompanionKey::new();
    let session = SessionKeyPair::generate().unwrap();
    let verified = open(&key, &session);
    let request = session.sign_request(PAIR, "attempt-1", Some("v7"), CompanionCommandV1::Stop { task_id: "task-1".into() }, None);
    verify_request(&request, &verified, PAIR, NOW).unwrap();
    assert_eq!(verify_request(&request, &verified, "session-pair-2", NOW), Err(CompanionErrorV1::RequestSignatureInvalid));
    let mut retargeted = request.clone();
    retargeted.command = CompanionCommandV1::Stop { task_id: "task-2".into() };
    assert_eq!(verify_request(&retargeted, &verified, PAIR, NOW), Err(CompanionErrorV1::RequestSignatureInvalid));
    let mut moved_version = request.clone();
    moved_version.state_version = Some("v8".into());
    assert_eq!(verify_request(&moved_version, &verified, PAIR, NOW), Err(CompanionErrorV1::RequestSignatureInvalid));
    assert_eq!(verify_request(&request, &verified, PAIR, NOW + 3600), Err(CompanionErrorV1::SessionExpired));
    // Another session's key cannot sign for this one.
    let other = SessionKeyPair::generate().unwrap();
    let forged = other.sign_request(PAIR, "attempt-1", Some("v7"), CompanionCommandV1::Stop { task_id: "task-1".into() }, None);
    assert_eq!(verify_request(&forged, &verified, PAIR, NOW), Err(CompanionErrorV1::RequestSignatureInvalid));
}

#[test]
fn malformed_commands_are_refused_before_their_signature() {
    let key = TestCompanionKey::new();
    let session = SessionKeyPair::generate().unwrap();
    let verified = open(&key, &session);
    let turn = |text: String, conversation_id: Option<String>| CompanionCommandV1::SendTurn {
        place: PlaceRefV1::Here { place_id: "p".into() },
        agent: "codex".into(),
        text,
        model: None,
        effort: None,
        conversation_id,
    };
    for command in [
        CompanionCommandV1::Stop { task_id: String::new() },
        CompanionCommandV1::Stop { task_id: "has space".into() },
        turn("  ".into(), None),
        turn("x".repeat(MAX_TEXT_BYTES + 1), None),
        turn("Go on".into(), Some("has space".into())),
        CompanionCommandV1::ContinueSession {
            session: SessionRefV1 { place: PlaceRefV1::Here { place_id: "p".into() }, agent: "codex".into(), session_id: String::new() },
            text: "Go on".into(),
            model: None,
            effort: None,
        },
        CompanionCommandV1::DetachSource { conversation_id: "c".into(), source_id: Some(String::new()) },
        CompanionCommandV1::SessionHistory {
            session: SessionRefV1 {
                place: PlaceRefV1::Shared { bridge_id: "b".into(), host_ref: "h".into(), scope_ref: "has space".into() },
                agent: "codex".into(),
                session_id: "s".into(),
            },
        },
        CompanionCommandV1::ShareFile { name: "../etc".into(), mime_type: "text/plain".into(), size: 1, blake3: "0".repeat(64), copy_to_clipboard: false },
        CompanionCommandV1::ShareFile { name: "a.txt".into(), mime_type: "text/plain".into(), size: 1, blake3: "zz".into(), copy_to_clipboard: false },
    ] {
        let request = session.sign_request(PAIR, "attempt-1", None, command, None);
        assert_eq!(verify_request(&request, &verified, PAIR, NOW), Err(CompanionErrorV1::InvalidInput));
    }
}

#[test]
fn the_wire_form_is_tagged_and_closed() {
    let command = CompanionCommandV1::DecideNative {
        task_id: "t".into(),
        review_ref: "r".into(),
        content_digest: "d".into(),
        decision: NativeDecisionV1::ApproveOnce,
    };
    let json = serde_json::to_value(&command).unwrap();
    assert_eq!(json["command"], "decide_native");
    assert_eq!(json["args"]["decision"], "approve_once");
    assert_eq!(serde_json::from_value::<CompanionCommandV1>(json).unwrap(), command);
    // Anything not on the allow-list does not parse.
    assert!(serde_json::from_str::<CompanionCommandV1>(r#"{"command":"open_terminal","args":{}}"#).is_err());
    assert!(serde_json::from_str::<CompanionCommandV1>(r#"{"command":"grant_full_access"}"#).is_err());
    assert!(serde_json::from_str::<CompanionCommandV1>(r#"{"command":"stop","args":{"task_id":"t","path":"/"}}"#).is_err());
    // A place is a Place id or a share; a folder path is not a field.
    let turn = CompanionCommandV1::SendTurn {
        place: PlaceRefV1::Shared { bridge_id: "b".into(), host_ref: "h".into(), scope_ref: "s".into() },
        agent: "codex".into(),
        text: "Go on".into(),
        model: None,
        effort: None,
        conversation_id: None,
    };
    let json = serde_json::to_value(&turn).unwrap();
    assert_eq!(json["args"]["place"]["kind"], "shared");
    assert_eq!(serde_json::from_value::<CompanionCommandV1>(json).unwrap(), turn);
    let with_path = r#"{"command":"send_turn","args":{"place":{"kind":"here","place_id":"p","folder":"/"},"agent":"codex","text":"x","model":null,"effort":null,"conversation_id":null}}"#;
    assert!(serde_json::from_str::<CompanionCommandV1>(with_path).is_err());
}

#[test]
fn step_up_is_configurable_and_asked_by_default_only_for_direct() {
    let policy = StepUpPolicyV1::default();
    assert!(!policy.requires(CommandClassV1::See));
    assert!(!policy.requires(CommandClassV1::Share));
    assert!(!policy.requires(CommandClassV1::Decide));
    assert!(!policy.requires(CommandClassV1::Act));
    assert!(policy.requires(CommandClassV1::Direct));
    let none = StepUpPolicyV1 { direct: false, ..policy };
    assert!(!none.requires(CommandClassV1::Direct));
    let approvals = StepUpPolicyV1 { decide: true, ..policy };
    assert!(approvals.requires(CommandClassV1::Decide));
    // See never asks, whatever the policy says.
    let all = StepUpPolicyV1 { share: true, decide: true, act: true, direct: true };
    assert!(!all.requires(CommandClassV1::See));
    assert_eq!(CompanionCommandV1::AcceptRequest { review_id: "r".into() }.class(), CommandClassV1::Direct);
    assert_eq!(CompanionCommandV1::DenyRequest { review_id: "r".into() }.class(), CommandClassV1::Act);
    assert_eq!(CompanionCommandV1::ShareText { text: "x".into(), copy_to_clipboard: true }.class(), CommandClassV1::Share);
}

#[test]
fn a_step_up_confirms_one_exact_action_once_and_briefly() {
    let key = TestCompanionKey::new();
    let public = key.public();
    let command = CompanionCommandV1::AcceptRequest { review_id: "review-1".into() };
    let step_up = StepUpV1 {
        host_nonce: "step-nonce".into(),
        signed_at: NOW,
        signature: key.sign(&step_up_message("grant-1", HOST, PAIR, &command, Some("v3"), "step-nonce", NOW)),
    };
    let context = StepUpContext { companion_key: &public, grant_id: "grant-1", host_ref: HOST, session_pair: PAIR, now: NOW + 5 };
    verify_step_up(&step_up, &command, Some("v3"), &context).unwrap();
    let other = CompanionCommandV1::AcceptRequest { review_id: "review-2".into() };
    assert_eq!(verify_step_up(&step_up, &other, Some("v3"), &context), Err(CompanionErrorV1::StepUpInvalid));
    assert_eq!(verify_step_up(&step_up, &command, Some("v4"), &context), Err(CompanionErrorV1::StepUpInvalid));
    let other_grant = StepUpContext { grant_id: "grant-2", ..context };
    assert_eq!(verify_step_up(&step_up, &command, Some("v3"), &other_grant), Err(CompanionErrorV1::StepUpInvalid));
    let late = StepUpContext { now: NOW + STEP_UP_MAX_AGE_SECONDS + CLOCK_SKEW_SECONDS + 1, ..context };
    assert_eq!(verify_step_up(&step_up, &command, Some("v3"), &late), Err(CompanionErrorV1::StepUpExpired));
    // The step-up rides inside the signed request: it cannot be swapped.
    let session = SessionKeyPair::generate().unwrap();
    let verified = open(&key, &session);
    let mut request = session.sign_request(PAIR, "attempt-9", Some("v3"), command, Some(step_up.clone()));
    verify_request(&request, &verified, PAIR, NOW).unwrap();
    request.step_up = Some(StepUpV1 { host_nonce: "other".into(), ..step_up });
    assert_eq!(verify_request(&request, &verified, PAIR, NOW), Err(CompanionErrorV1::RequestSignatureInvalid));
}
