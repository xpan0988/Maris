use maris_companion::{
    certificate_message, encode, enrollment_message, step_up_message, CompanionCommandV1,
    NativeDecisionV1, SessionCertificateV1, SessionKeyPair, StepUpV1, SESSION_SCHEMA,
};
use ring::{
    rand::SystemRandom,
    signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING},
};

use super::*;

const HOST: &str = "host-mac";
const PAIR: &str = "link-1";
const PHONE: [u8; 32] = [7; 32];
const NOW: i64 = 1_800_000_000;

fn paths() -> AppPaths {
    let root = std::env::temp_dir().join(format!("maris_companion_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let paths = AppPaths {
        app_data_dir: root.clone(),
        db_path: root.join("db.sqlite"),
        payloads_dir: root.join("payloads"),
        inbox_dir: root.join("inbox"),
        temp_dir: root.join("temp"),
        logs_dir: root.join("logs"),
        config_path: root.join("config.json"),
    };
    storage::init_database(&paths).unwrap();
    paths
}

/// The phone: a software stand-in for its hardware Companion key, and its
/// app-session key once unlocked.
struct Phone {
    key: EcdsaKeyPair,
    session: SessionKeyPair,
}

impl Phone {
    fn new() -> Self {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        Self {
            key: EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
                .unwrap(),
            session: SessionKeyPair::generate().unwrap(),
        }
    }

    fn sign(&self, message: &[u8]) -> String {
        encode(
            self.key
                .sign(&SystemRandom::new(), message)
                .unwrap()
                .as_ref(),
        )
    }

    fn fingerprint(&self) -> String {
        CompanionPublicKey::from_x963(self.key.public_key().as_ref())
            .unwrap()
            .fingerprint()
    }

    fn enrollment(&self, pair: &str, nonce: &str) -> EnrollmentV1 {
        EnrollmentV1 {
            companion_key: encode(self.key.public_key().as_ref()),
            notification_key: encode(&[1; 32]),
            label: "iPhone".into(),
            signature: self.sign(&enrollment_message(HOST, &PHONE, pair, nonce)),
        }
    }

    fn proof(&self, pair: &str, nonce: &str, lifetime: i64) -> SessionProofV1 {
        let session_key = self.session.public_key();
        let certificate = SessionCertificateV1 {
            schema: SESSION_SCHEMA.into(),
            phone_device_key: encode(&PHONE),
            session_key: encode(&session_key),
            issued_at: NOW,
            not_after: NOW + lifetime,
            signature: self.sign(&certificate_message(
                &PHONE,
                &session_key,
                NOW,
                NOW + lifetime,
            )),
        };
        self.session.prove(certificate, HOST, pair, nonce)
    }

    fn request(&self, attempt: &str, command: CompanionCommandV1) -> CompanionRequestV1 {
        self.session
            .sign_request(PAIR, attempt, Some("v1"), command, None)
    }

    fn confirmed(
        &self,
        grant_id: &str,
        nonce: &str,
        attempt: &str,
        command: CompanionCommandV1,
    ) -> CompanionRequestV1 {
        let step_up = StepUpV1 {
            host_nonce: nonce.into(),
            signed_at: NOW,
            signature: self.sign(&step_up_message(
                grant_id,
                HOST,
                PAIR,
                &command,
                Some("v1"),
                nonce,
                NOW,
            )),
        };
        self.session
            .sign_request(PAIR, attempt, Some("v1"), command, Some(step_up))
    }
}

fn granted(
    service: &mut CompanionService,
    paths: &AppPaths,
    phone: &Phone,
    policy: Option<StepUpPolicyV1>,
) -> CompanionGrantViewV1 {
    service.link_opened(PAIR, PHONE, "host-phone");
    let nonce = service.issue_nonce(PAIR).unwrap();
    let pending = service
        .receive_enrollment(PAIR, &phone.enrollment(PAIR, &nonce), NOW)
        .unwrap();
    service
        .grant(
            paths,
            &GrantCompanionV1 {
                enrollment_id: pending.enrollment_id,
                expected_fingerprint: phone.fingerprint(),
                step_up_policy: policy,
                lapse_days: None,
                understood: true,
            },
            NOW,
        )
        .unwrap()
}

fn unlocked(service: &mut CompanionService, paths: &AppPaths, phone: &Phone) {
    let nonce = service.issue_nonce(PAIR).unwrap();
    service
        .open_app_session(paths, PAIR, &phone.proof(PAIR, &nonce, 3600), NOW)
        .unwrap();
}

fn stop(task: &str) -> CompanionCommandV1 {
    CompanionCommandV1::Stop {
        task_id: task.into(),
    }
}

#[test]
fn enrollment_grants_nothing_until_the_hosts_user_consents() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    service.link_opened(PAIR, PHONE, "host-phone");
    // Without a nonce issued on this link session, nothing is received.
    assert!(service
        .receive_enrollment(PAIR, &phone.enrollment(PAIR, "made-up"), NOW)
        .is_err());
    let nonce = service.issue_nonce(PAIR).unwrap();
    let pending = service
        .receive_enrollment(PAIR, &phone.enrollment(PAIR, &nonce), NOW)
        .unwrap();
    assert_eq!(pending.fingerprint, phone.fingerprint());
    assert_eq!(service.pending_enrollments(NOW), vec![pending.clone()]);
    assert!(service
        .pending_enrollments(NOW + ENROLLMENT_TTL_SECONDS)
        .is_empty());
    let nonce = service.issue_nonce(PAIR).unwrap();
    let pending = service
        .receive_enrollment(PAIR, &phone.enrollment(PAIR, &nonce), NOW)
        .unwrap();
    assert!(service.list(&paths, NOW).unwrap().is_empty());
    // The phone cannot open a session yet.
    let nonce = service.issue_nonce(PAIR).unwrap();
    let refused = service
        .open_app_session(&paths, PAIR, &phone.proof(PAIR, &nonce, 3600), NOW)
        .unwrap_err();
    assert_eq!(refused.code, "companion_grant_inactive");
    let request = |understood: bool, fingerprint: &str| GrantCompanionV1 {
        enrollment_id: pending.enrollment_id.clone(),
        expected_fingerprint: fingerprint.into(),
        step_up_policy: None,
        lapse_days: None,
        understood,
    };
    assert_eq!(
        service
            .grant(&paths, &request(false, &phone.fingerprint()), NOW)
            .unwrap_err()
            .code,
        "companion_consent_required"
    );
    assert_eq!(
        service
            .grant(&paths, &request(true, "0000-0000"), NOW)
            .unwrap_err()
            .code,
        "companion_fingerprint_mismatch"
    );
    let late = service
        .grant(
            &paths,
            &request(true, &phone.fingerprint()),
            NOW + ENROLLMENT_TTL_SECONDS,
        )
        .unwrap_err();
    assert_eq!(late.code, "companion_enrollment_expired");
}

#[test]
fn an_unlocked_companion_acts_without_prompting_and_never_twice() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    let grant = granted(&mut service, &paths, &phone, None);
    assert_eq!(grant.step_up_policy, StepUpPolicyV1::default());
    // No app session yet.
    assert_eq!(
        service
            .authorize(&paths, PAIR, &phone.request("a1", stop("t1")), NOW)
            .unwrap_err()
            .code,
        "companion_session_required"
    );
    unlocked(&mut service, &paths, &phone);
    let authorized = service
        .authorize(&paths, PAIR, &phone.request("a1", stop("t1")), NOW + 1)
        .unwrap();
    assert_eq!(authorized.class, CommandClassV1::Act);
    assert_eq!(authorized.grant_id, grant.grant_id);
    assert_eq!(authorized.state_version.as_deref(), Some("v1"));
    let decide = CompanionCommandV1::DecideNative {
        task_id: "t1".into(),
        review_ref: "r1".into(),
        content_digest: "d1".into(),
        decision: NativeDecisionV1::ApproveOnce,
    };
    service
        .authorize(&paths, PAIR, &phone.request("a2", decide), NOW + 2)
        .unwrap();
    let share = CompanionCommandV1::ShareText {
        text: "hello".into(),
        copy_to_clipboard: true,
    };
    service
        .authorize(&paths, PAIR, &phone.request("a3", share), NOW + 3)
        .unwrap();
    // The same attempt again is refused: resolve by reading, never resend.
    let repeat = service
        .authorize(&paths, PAIR, &phone.request("a1", stop("t1")), NOW + 4)
        .unwrap_err();
    assert_eq!(repeat.code, "companion_attempt_repeated");
    // Another link session has no app session of its own.
    service.link_opened("link-2", PHONE, "host-phone");
    let elsewhere = phone
        .session
        .sign_request("link-2", "a9", None, stop("t1"), None);
    assert_eq!(
        service
            .authorize(&paths, "link-2", &elsewhere, NOW)
            .unwrap_err()
            .code,
        "companion_session_required"
    );
    assert_eq!(
        service.list(&paths, NOW).unwrap()[0].last_used_at,
        Some(NOW + 3)
    );
}

#[test]
fn direct_actions_ask_for_a_one_shot_confirmation_by_default() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    let grant = granted(&mut service, &paths, &phone, None);
    unlocked(&mut service, &paths, &phone);
    let accept = || CompanionCommandV1::AcceptRequest {
        review_id: "review-1".into(),
    };
    let refused = service
        .authorize(&paths, PAIR, &phone.request("a1", accept()), NOW)
        .unwrap_err();
    assert_eq!(refused.code, "companion_step_up_required");
    // A nonce the Host never issued is refused.
    let invented = phone.confirmed(&grant.grant_id, "companion-step-up-x", "a2", accept());
    assert_eq!(
        service
            .authorize(&paths, PAIR, &invented, NOW)
            .unwrap_err()
            .code,
        "companion_step_up_expired"
    );
    let nonce = service.issue_step_up_nonce(PAIR, NOW).unwrap();
    service
        .authorize(
            &paths,
            PAIR,
            &phone.confirmed(&grant.grant_id, &nonce, "a3", accept()),
            NOW,
        )
        .unwrap();
    // The nonce is spent.
    let again = phone.confirmed(&grant.grant_id, &nonce, "a4", accept());
    assert_eq!(
        service
            .authorize(&paths, PAIR, &again, NOW)
            .unwrap_err()
            .code,
        "companion_step_up_expired"
    );
    // A confirmation of one action does not cover another.
    let nonce = service.issue_step_up_nonce(PAIR, NOW).unwrap();
    let mut swapped = phone.confirmed(&grant.grant_id, &nonce, "a5", accept());
    swapped.command = CompanionCommandV1::AcceptRequest {
        review_id: "review-2".into(),
    };
    assert!(service.authorize(&paths, PAIR, &swapped, NOW).is_err());
    // A nonce left unused expires.
    let nonce = service.issue_step_up_nonce(PAIR, NOW).unwrap();
    let stale = phone.confirmed(&grant.grant_id, &nonce, "a6", accept());
    assert_eq!(
        service
            .authorize(&paths, PAIR, &stale, NOW + STEP_UP_NONCE_TTL_SECONDS)
            .unwrap_err()
            .code,
        "companion_step_up_expired"
    );
}

#[test]
fn the_hosts_user_chooses_which_actions_ask_for_confirmation() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    let none = StepUpPolicyV1 {
        share: false,
        decide: false,
        act: false,
        direct: false,
    };
    let grant = granted(&mut service, &paths, &phone, Some(none));
    unlocked(&mut service, &paths, &phone);
    let accept = CompanionCommandV1::AcceptRequest {
        review_id: "review-1".into(),
    };
    service
        .authorize(&paths, PAIR, &phone.request("a1", accept), NOW)
        .unwrap();
    // Asking for approvals too takes effect on the next request.
    let approvals = StepUpPolicyV1 {
        decide: true,
        ..none
    };
    service
        .set_step_up_policy(&paths, &grant.grant_id, approvals)
        .unwrap();
    let decide = CompanionCommandV1::DecideNative {
        task_id: "t".into(),
        review_ref: "r".into(),
        content_digest: "d".into(),
        decision: NativeDecisionV1::Deny,
    };
    let refused = service
        .authorize(&paths, PAIR, &phone.request("a2", decide), NOW)
        .unwrap_err();
    assert_eq!(refused.code, "companion_step_up_required");
    service
        .authorize(&paths, PAIR, &phone.request("a3", stop("t")), NOW)
        .unwrap();
    assert_eq!(
        service.list(&paths, NOW).unwrap()[0].step_up_policy,
        approvals
    );
}

#[test]
fn revocation_at_the_host_ends_the_session_at_once() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    let grant = granted(&mut service, &paths, &phone, None);
    unlocked(&mut service, &paths, &phone);
    service
        .authorize(&paths, PAIR, &phone.request("a1", stop("t")), NOW)
        .unwrap();
    service.revoke(&paths, &grant.grant_id, NOW + 1).unwrap();
    let refused = service
        .authorize(&paths, PAIR, &phone.request("a2", stop("t")), NOW + 2)
        .unwrap_err();
    assert_eq!(refused.code, "companion_session_required");
    let nonce = service.issue_nonce(PAIR).unwrap();
    let reopened = service
        .open_app_session(&paths, PAIR, &phone.proof(PAIR, &nonce, 3600), NOW + 3)
        .unwrap_err();
    assert_eq!(reopened.code, "companion_grant_inactive");
    assert!(service.list(&paths, NOW).unwrap().is_empty());
    assert_eq!(
        service
            .revoke(&paths, &grant.grant_id, NOW)
            .unwrap_err()
            .code,
        "companion_not_found"
    );
}

#[test]
fn revocation_written_elsewhere_is_seen_on_the_next_request() {
    // The grant is read again for every request, so a revocation stored by
    // another path (a later "Forget this phone", for example) counts at once.
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    let grant = granted(&mut service, &paths, &phone, None);
    unlocked(&mut service, &paths, &phone);
    assert!(storage::revoke_companion_grant(&paths, &grant.grant_id, NOW).unwrap());
    let refused = service
        .authorize(&paths, PAIR, &phone.request("a1", stop("t")), NOW + 1)
        .unwrap_err();
    assert_eq!(refused.code, "companion_grant_inactive");
}

#[test]
fn the_app_session_ends_when_its_certificate_does_and_with_its_link() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    granted(&mut service, &paths, &phone, None);
    let nonce = service.issue_nonce(PAIR).unwrap();
    let opened = service
        .open_app_session(&paths, PAIR, &phone.proof(PAIR, &nonce, 600), NOW)
        .unwrap();
    assert_eq!(opened.not_after, NOW + 600);
    assert_eq!(
        opened.step_up_policy,
        maris_companion::StepUpPolicyV1::default()
    );
    let refused = service
        .authorize(&paths, PAIR, &phone.request("a1", stop("t")), NOW + 600)
        .unwrap_err();
    assert_eq!(refused.code, "companion_session_expired");
    // A proof replayed with a spent nonce does not reopen it.
    let replayed = service
        .open_app_session(&paths, PAIR, &phone.proof(PAIR, &nonce, 600), NOW)
        .unwrap_err();
    assert_eq!(replayed.code, "companion_session_proof_invalid");
    unlocked(&mut service, &paths, &phone);
    service.link_closed(PAIR);
    let gone = service
        .authorize(&paths, PAIR, &phone.request("a2", stop("t")), NOW + 1)
        .unwrap_err();
    assert_eq!(gone.code, "companion_link_required");
}

#[test]
fn an_unused_grant_lapses_when_its_user_asked_for_it() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let phone = Phone::new();
    service.link_opened(PAIR, PHONE, "host-phone");
    let nonce = service.issue_nonce(PAIR).unwrap();
    let pending = service
        .receive_enrollment(PAIR, &phone.enrollment(PAIR, &nonce), NOW)
        .unwrap();
    service
        .grant(
            &paths,
            &GrantCompanionV1 {
                enrollment_id: pending.enrollment_id,
                expected_fingerprint: phone.fingerprint(),
                step_up_policy: None,
                lapse_days: Some(7),
                understood: true,
            },
            NOW,
        )
        .unwrap();
    let week = 7 * 24 * 3600;
    let nonce = service.issue_nonce(PAIR).unwrap();
    service
        .open_app_session(&paths, PAIR, &phone.proof(PAIR, &nonce, 3600), NOW + 10)
        .unwrap();
    assert!(!service.list(&paths, NOW + 10).unwrap()[0].lapsed);
    assert!(service.list(&paths, NOW + 10 + week).unwrap()[0].lapsed);
    let refused = service
        .authorize(
            &paths,
            PAIR,
            &phone.request("a1", stop("t")),
            NOW + 10 + week,
        )
        .unwrap_err();
    assert_eq!(refused.code, "companion_grant_inactive");
}

#[test]
fn granting_a_phone_again_replaces_its_older_grant() {
    let paths = paths();
    let mut service = CompanionService::new(HOST);
    let old = Phone::new();
    let first = granted(&mut service, &paths, &old, None);
    unlocked(&mut service, &paths, &old);
    // The same phone re-enrolls with a new Companion key (a restored phone).
    let new = Phone::new();
    let second = granted(&mut service, &paths, &new, None);
    assert_ne!(first.grant_id, second.grant_id);
    let grants = service.list(&paths, NOW).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].fingerprint, new.fingerprint());
    // The old key's session ended, and the old key opens nothing.
    assert_eq!(
        service
            .authorize(&paths, PAIR, &old.request("a1", stop("t")), NOW)
            .unwrap_err()
            .code,
        "companion_session_required"
    );
    let nonce = service.issue_nonce(PAIR).unwrap();
    assert!(service
        .open_app_session(&paths, PAIR, &old.proof(PAIR, &nonce, 3600), NOW)
        .is_err());
}
