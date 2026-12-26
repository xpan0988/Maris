//! The Companion: this Host's user, present through their phone
//! (docs/research/mobile-product-definition.md §7).
//!
//! A phone becomes a Companion only through `grant`, a local command this
//! Host's user runs after consent, for the exact phone device key and
//! Companion key the phone proved on its link session (`receive_enrollment`).
//! Nothing a peer or the phone sends creates, widens or restores a grant.
//!
//! Every request then passes three separate checks, each re-run when the
//! request arrives, never cached from an earlier one:
//! - **authority**: the grant is read again from storage: not revoked, not
//!   lapsed, still the grant this app session was opened under;
//! - **the person**: an app session opened on this link session with a
//!   certificate the Companion key signed after the user authenticated, and
//!   not past its end (`maris_companion::verify_session`);
//! - **the request**: signed by that session for this link session, this
//!   attempt id (never accepted twice), the state version and the exact
//!   command; plus, where the grant's policy asks for it, a step-up over the
//!   exact action with a one-shot nonce this Host issued.
//!
//! What a command may then do is the existing command's own business: it
//! still checks its own state (review pending and unexpired, session still
//! ending where the user saw it, Place still the Host's) before acting. The
//! Companion adds no owner type, no admission principal and no execution
//! path. Lifetimes stay apart: an app session's end never ends a decision
//! pending on this Host, and a pending decision's lifetime never extends a
//! credential.
//!
//! The link layer (`link`) carries these messages. It calls `link_opened`
//! once the phone has proven its device key on a link session, and
//! `link_closed` when that session ends. Pairing a phone on the link is not a
//! grant either: it lets the phone connect and ask, nothing more.

mod act;
mod attention;
mod dispatch;
pub(crate) mod items;
pub(crate) mod link;
pub(crate) mod local;
mod movement;
pub(crate) mod push;
mod see;
mod shared;

use std::collections::{HashMap, HashSet, VecDeque};

use maris_companion::{
    self as protocol, CommandClassV1, CompanionCommandV1, CompanionErrorV1, CompanionPublicKey,
    CompanionRequestV1, EnrollmentV1, SessionContext, SessionProofV1, StepUpContext,
    StepUpPolicyV1, VerifiedSessionV1,
};
use serde::{Deserialize, Serialize};

use crate::storage::{self, AppPaths, StoredCompanionGrant};

/// How long a pairing code shown for a phone stays usable.
pub(crate) const PAIRING_WINDOW_SECONDS: i64 = 10 * 60;
/// Pairing queries one code answers. Each is one online guess at 8 digits.
const PAIRING_MAX_ANSWERS: u32 = 20;

/// How long a phone's enrollment waits for this Host's user to grant it.
pub(crate) const ENROLLMENT_TTL_SECONDS: i64 = 10 * 60;
/// How long a step-up nonce may wait to be used.
pub(crate) const STEP_UP_NONCE_TTL_SECONDS: i64 = 2 * 60;
const MAX_PENDING_ENROLLMENTS: usize = 4;
const MAX_STEP_UP_NONCES: usize = 8;
/// Attempt ids remembered per app session, to refuse a repeat.
const MAX_ATTEMPTS_REMEMBERED: usize = 1024;
const DAY_SECONDS: i64 = 24 * 60 * 60;

/// Why a Companion request was refused, with a stable code for the phone.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompanionRefusalV1 {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl CompanionRefusalV1 {
    fn new(code: &'static str, message: &str) -> Self {
        Self {
            code,
            message: message.to_owned(),
        }
    }

    fn no_link() -> Self {
        Self::new(
            "companion_link_required",
            "The phone is not connected on this link.",
        )
    }

    fn no_session() -> Self {
        Self::new(
            "companion_session_required",
            "Unlock the app on the phone to open a session.",
        )
    }

    fn grant_inactive() -> Self {
        Self::new(
            "companion_grant_inactive",
            "This phone is no longer a Companion of this computer.",
        )
    }

    fn storage(error: crate::error::AppError) -> Self {
        Self {
            code: "companion_unavailable",
            message: error.message(),
        }
    }
}

impl From<CompanionErrorV1> for CompanionRefusalV1 {
    fn from(error: CompanionErrorV1) -> Self {
        Self::new(error.code(), error.message())
    }
}

type Refusable<T> = Result<T, CompanionRefusalV1>;

/// A Companion grant, for this Host's own user.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompanionGrantViewV1 {
    pub(crate) grant_id: String,
    /// The paired phone it names.
    pub(crate) phone_host_ref: String,
    pub(crate) label: String,
    /// The Companion key's fingerprint, as the phone shows it.
    pub(crate) fingerprint: String,
    pub(crate) step_up_policy: StepUpPolicyV1,
    pub(crate) lapse_days: Option<i64>,
    pub(crate) granted_at: i64,
    pub(crate) last_used_at: Option<i64>,
    /// Unused for longer than `lapse_days`: it allows nothing until granted
    /// again.
    pub(crate) lapsed: bool,
}

/// A phone waiting for this Host's user to make it a Companion.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PendingEnrollmentViewV1 {
    pub(crate) enrollment_id: String,
    /// The paired phone that asks.
    pub(crate) phone_host_ref: String,
    pub(crate) label: String,
    pub(crate) fingerprint: String,
    pub(crate) expires_at: i64,
}

/// The local command that makes a phone a Companion.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct GrantCompanionV1 {
    pub(crate) enrollment_id: String,
    /// The fingerprint the user compared with the phone's screen.
    pub(crate) expected_fingerprint: String,
    #[serde(default)]
    pub(crate) step_up_policy: Option<StepUpPolicyV1>,
    #[serde(default)]
    pub(crate) lapse_days: Option<i64>,
    /// The user confirmed what a Companion may do.
    pub(crate) understood: bool,
}

/// A request that passed every check, for the command it names to run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct AuthorizedRequestV1 {
    pub(crate) grant_id: String,
    /// The phone the grant names, and the link session it asked on.
    pub(crate) phone_host_ref: String,
    pub(crate) session_pair: String,
    pub(crate) attempt_id: String,
    pub(crate) state_version: Option<String>,
    pub(crate) class: CommandClassV1,
    pub(crate) command: CompanionCommandV1,
}

struct PendingEnrollment {
    phone_device_key: String,
    phone_host_ref: String,
    companion_key: CompanionPublicKey,
    label: String,
    expires_at: i64,
}

struct AppSession {
    grant_id: String,
    verified: VerifiedSessionV1,
    attempts: HashSet<String>,
    attempt_order: VecDeque<String>,
    step_up_nonces: HashMap<String, i64>,
}

struct Link {
    phone_device_key: [u8; 32],
    phone_host_ref: String,
    /// One-shot nonce for enrollment or opening the app session.
    nonce: Option<String>,
    session: Option<AppSession>,
}

/// Process-local Companion state: link sessions, enrollments waiting for
/// consent, and app sessions. Grants are durable, in storage.
pub(crate) struct CompanionService {
    local_host_ref: String,
    links: HashMap<String, Link>,
    enrollments: HashMap<String, PendingEnrollment>,
    pairing: Option<PairingWindow>,
}

/// The code and ticket this Host shows for pairing a phone. One code pairs
/// one phone, within its time and its budget of answers.
struct PairingWindow {
    ticket: String,
    code: String,
    expires_at: i64,
    answers: u32,
}

/// What this Host shows the phone to scan: the ticket and the code, which
/// the phone needs both of.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompanionPairingV1 {
    pub(crate) ticket: String,
    pub(crate) code: String,
    pub(crate) expires_at: i64,
}

fn random_id(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4().simple())
}

fn policy_of(grant: &StoredCompanionGrant) -> StepUpPolicyV1 {
    // A policy that does not parse asks for step-up everywhere it can.
    serde_json::from_str(&grant.step_up_policy).unwrap_or(StepUpPolicyV1 {
        share: true,
        decide: true,
        act: true,
        direct: true,
    })
}

fn lapsed(grant: &StoredCompanionGrant, now: i64) -> bool {
    grant.lapse_days.is_some_and(|days| {
        grant
            .last_used_at
            .unwrap_or(grant.granted_at)
            .saturating_add(days.saturating_mul(DAY_SECONDS))
            <= now
    })
}

fn view(grant: &StoredCompanionGrant, now: i64) -> CompanionGrantViewV1 {
    CompanionGrantViewV1 {
        grant_id: grant.grant_id.clone(),
        phone_host_ref: grant.phone_host_ref.clone(),
        label: grant.label.clone(),
        fingerprint: CompanionPublicKey::from_base64(&grant.companion_key)
            .map(|key| key.fingerprint())
            .unwrap_or_default(),
        step_up_policy: policy_of(grant),
        lapse_days: grant.lapse_days,
        granted_at: grant.granted_at,
        last_used_at: grant.last_used_at,
        lapsed: lapsed(grant, now),
    }
}

impl CompanionService {
    pub(crate) fn new(local_host_ref: impl Into<String>) -> Self {
        Self {
            local_host_ref: local_host_ref.into(),
            links: HashMap::new(),
            enrollments: HashMap::new(),
            pairing: None,
        }
    }

    // --- Pairing (local) ---------------------------------------------------

    /// Opens a pairing window: a fresh ticket id and 8-digit code, replacing
    /// any window still open. The caller wraps the ticket id with this Host's
    /// carrier card for the QR code.
    pub(crate) fn open_pairing(&mut self, now: i64) -> (String, String, i64) {
        use rand::Rng as _;
        let ticket = uuid::Uuid::new_v4().simple().to_string();
        let code = format!("{:08}", rand::rngs::OsRng.gen_range(0..100_000_000u32));
        let expires_at = now + PAIRING_WINDOW_SECONDS;
        self.pairing = Some(PairingWindow {
            ticket: ticket.clone(),
            code: code.clone(),
            expires_at,
            answers: 0,
        });
        (ticket, code, expires_at)
    }

    pub(crate) fn close_pairing(&mut self) {
        self.pairing = None;
    }

    /// The window still open, to show again: its ticket id, code and end.
    pub(crate) fn pairing_shown(&mut self, now: i64) -> Option<(String, String, i64)> {
        self.pairing_open(now).then(|| {
            self.pairing.as_ref().map(|window| {
                (
                    window.ticket.clone(),
                    window.code.clone(),
                    window.expires_at,
                )
            })
        })?
    }

    pub(crate) fn pairing_open(&mut self, now: i64) -> bool {
        self.pairing.take_if(|window| window.expires_at <= now);
        self.pairing.is_some()
    }

    /// Spends one answer of the window `ticket` names. Returns its code and
    /// when it ends; the window closes once its answers are spent.
    pub(crate) fn answer_pairing(&mut self, ticket: &str, now: i64) -> Option<(String, i64)> {
        if !self.pairing_open(now) {
            return None;
        }
        let window = self
            .pairing
            .as_mut()
            .filter(|window| window.ticket == ticket)?;
        window.answers += 1;
        let answer = (window.code.clone(), window.expires_at);
        if window.answers >= PAIRING_MAX_ANSWERS {
            self.pairing = None;
        }
        Some(answer)
    }

    // --- Link sessions ----------------------------------------------------

    /// A phone proved `phone_device_key` on link session `session_pair`.
    pub(crate) fn link_opened(
        &mut self,
        session_pair: &str,
        phone_device_key: [u8; 32],
        phone_host_ref: &str,
    ) {
        self.links.insert(
            session_pair.to_owned(),
            Link {
                phone_device_key,
                phone_host_ref: phone_host_ref.to_owned(),
                nonce: None,
                session: None,
            },
        );
    }

    /// Paired phones with a link open now, and whether its app session is
    /// open (the user is signed in to the app on it).
    pub(crate) fn connected_phones(&self, now: i64) -> HashMap<String, bool> {
        let mut phones = HashMap::new();
        for link in self.links.values() {
            let open = link
                .session
                .as_ref()
                .is_some_and(|session| session.verified.not_after > now);
            *phones.entry(link.phone_host_ref.clone()).or_insert(false) |= open;
        }
        phones
    }

    /// The link session ended; its app session ends with it.
    pub(crate) fn link_closed(&mut self, session_pair: &str) {
        self.links.remove(session_pair);
    }

    /// A fresh one-shot nonce for enrollment or for opening the app session
    /// on this link session. A newer one replaces an unused older one.
    pub(crate) fn issue_nonce(&mut self, session_pair: &str) -> Refusable<String> {
        let link = self
            .links
            .get_mut(session_pair)
            .ok_or_else(CompanionRefusalV1::no_link)?;
        let nonce = random_id("companion-nonce");
        link.nonce = Some(nonce.clone());
        Ok(nonce)
    }

    fn spend_nonce(link: &mut Link, presented: &str) -> Refusable<()> {
        match link.nonce.take() {
            Some(nonce) if nonce == presented => Ok(()),
            _ => Err(CompanionRefusalV1::from(
                CompanionErrorV1::SessionProofInvalid,
            )),
        }
    }

    // --- Enrollment and grants (local) -------------------------------------

    /// A phone asks to become a Companion. It must prove its Companion key
    /// over this link session and the nonce issued on it. Nothing is granted:
    /// the enrollment waits for this Host's user.
    pub(crate) fn receive_enrollment(
        &mut self,
        session_pair: &str,
        enrollment: &EnrollmentV1,
        now: i64,
    ) -> Refusable<PendingEnrollmentViewV1> {
        self.enrollments
            .retain(|_, pending| pending.expires_at > now);
        let link = self
            .links
            .get_mut(session_pair)
            .ok_or_else(CompanionRefusalV1::no_link)?;
        let nonce = link.nonce.clone().unwrap_or_default();
        Self::spend_nonce(link, &nonce)?;
        let verified = protocol::verify_enrollment(
            enrollment,
            &self.local_host_ref,
            &link.phone_device_key,
            session_pair,
            &nonce,
        )?;
        let phone_device_key = protocol::encode(&link.phone_device_key);
        let phone_host_ref = link.phone_host_ref.clone();
        // One waiting enrollment per phone; a bounded number in all.
        self.enrollments
            .retain(|_, pending| pending.phone_device_key != phone_device_key);
        if self.enrollments.len() >= MAX_PENDING_ENROLLMENTS {
            return Err(CompanionRefusalV1::new(
                "companion_enrollment_capacity",
                "Too many phones are waiting to be added. Try again in a few minutes.",
            ));
        }
        let enrollment_id = random_id("companion-enrollment");
        let pending = PendingEnrollment {
            phone_device_key,
            phone_host_ref,
            label: verified.label,
            expires_at: now + ENROLLMENT_TTL_SECONDS,
            companion_key: verified.companion_key,
        };
        let view = PendingEnrollmentViewV1 {
            enrollment_id: enrollment_id.clone(),
            phone_host_ref: pending.phone_host_ref.clone(),
            label: pending.label.clone(),
            fingerprint: pending.companion_key.fingerprint(),
            expires_at: pending.expires_at,
        };
        self.enrollments.insert(enrollment_id, pending);
        Ok(view)
    }

    pub(crate) fn pending_enrollments(&mut self, now: i64) -> Vec<PendingEnrollmentViewV1> {
        self.enrollments
            .retain(|_, pending| pending.expires_at > now);
        let mut views: Vec<_> = self
            .enrollments
            .iter()
            .map(|(id, pending)| PendingEnrollmentViewV1 {
                enrollment_id: id.clone(),
                phone_host_ref: pending.phone_host_ref.clone(),
                label: pending.label.clone(),
                fingerprint: pending.companion_key.fingerprint(),
                expires_at: pending.expires_at,
            })
            .collect();
        views.sort_by(|left, right| left.expires_at.cmp(&right.expires_at));
        views
    }

    /// Makes a waiting phone a Companion. Local only: this Host's user, after
    /// confirming what it allows and comparing the fingerprint.
    pub(crate) fn grant(
        &mut self,
        paths: &AppPaths,
        request: &GrantCompanionV1,
        now: i64,
    ) -> Refusable<CompanionGrantViewV1> {
        if !request.understood {
            return Err(CompanionRefusalV1::new(
                "companion_consent_required",
                "Confirm what a Companion may do before adding the phone.",
            ));
        }
        if request
            .lapse_days
            .is_some_and(|days| !(1..=365).contains(&days))
        {
            return Err(CompanionRefusalV1::from(CompanionErrorV1::InvalidInput));
        }
        self.enrollments
            .retain(|_, pending| pending.expires_at > now);
        let pending = self
            .enrollments
            .get(&request.enrollment_id)
            .ok_or_else(|| {
                CompanionRefusalV1::new(
                    "companion_enrollment_expired",
                    "The phone's request to be added has expired. Scan the code again.",
                )
            })?;
        if pending.companion_key.fingerprint() != request.expected_fingerprint {
            return Err(CompanionRefusalV1::new(
                "companion_fingerprint_mismatch",
                "The phone's key does not match the fingerprint you compared.",
            ));
        }
        let policy = request.step_up_policy.unwrap_or_default();
        let grant = StoredCompanionGrant {
            grant_id: random_id("companion"),
            phone_device_key: pending.phone_device_key.clone(),
            phone_host_ref: pending.phone_host_ref.clone(),
            local_host_ref: self.local_host_ref.clone(),
            companion_key: pending.companion_key.to_base64(),
            label: pending.label.clone(),
            step_up_policy: serde_json::to_string(&policy).unwrap_or_default(),
            lapse_days: request.lapse_days,
            granted_at: now,
            last_used_at: None,
            revoked_at: None,
        };
        storage::insert_companion_grant(paths, &grant).map_err(CompanionRefusalV1::storage)?;
        self.enrollments.remove(&request.enrollment_id);
        // An app session under an older grant of this phone ends now.
        self.end_sessions_of_phone(&grant.phone_device_key);
        Ok(view(&grant, now))
    }

    /// Ends a grant: stored first, so every later request is refused, and its
    /// app sessions end now. Runs already started are the user's own and
    /// keep running.
    pub(crate) fn revoke(&mut self, paths: &AppPaths, grant_id: &str, now: i64) -> Refusable<()> {
        if !storage::revoke_companion_grant(paths, grant_id, now)
            .map_err(CompanionRefusalV1::storage)?
        {
            return Err(CompanionRefusalV1::new(
                "companion_not_found",
                "That phone is not a Companion of this computer.",
            ));
        }
        for link in self.links.values_mut() {
            if link
                .session
                .as_ref()
                .is_some_and(|session| session.grant_id == grant_id)
            {
                link.session = None;
            }
        }
        Ok(())
    }

    /// Chooses which actions ask for confirmation on the phone. Local only.
    pub(crate) fn set_step_up_policy(
        &mut self,
        paths: &AppPaths,
        grant_id: &str,
        policy: StepUpPolicyV1,
    ) -> Refusable<()> {
        let json = serde_json::to_string(&policy).unwrap_or_default();
        if !storage::set_companion_step_up_policy(paths, grant_id, &json)
            .map_err(CompanionRefusalV1::storage)?
        {
            return Err(CompanionRefusalV1::new(
                "companion_not_found",
                "That phone is not a Companion of this computer.",
            ));
        }
        Ok(())
    }

    pub(crate) fn list(&self, paths: &AppPaths, now: i64) -> Refusable<Vec<CompanionGrantViewV1>> {
        Ok(storage::unrevoked_companion_grants(paths)
            .map_err(CompanionRefusalV1::storage)?
            .iter()
            .map(|grant| view(grant, now))
            .collect())
    }

    /// Forgets a paired phone (local): it cannot connect again until it is
    /// paired again, its grants are revoked, and its links and enrollments
    /// here end at once.
    pub(crate) fn forget_phone(
        &mut self,
        paths: &AppPaths,
        phone_host_ref: &str,
        now: i64,
    ) -> Refusable<bool> {
        let removed = storage::forget_companion_device(paths, phone_host_ref, now)
            .map_err(CompanionRefusalV1::storage)?;
        self.links
            .retain(|_, link| link.phone_host_ref != phone_host_ref);
        self.enrollments
            .retain(|_, pending| pending.phone_host_ref != phone_host_ref);
        Ok(removed)
    }

    fn end_sessions_of_phone(&mut self, phone_device_key: &str) {
        for link in self.links.values_mut() {
            if protocol::encode(&link.phone_device_key) == phone_device_key {
                link.session = None;
            }
        }
    }

    // --- App sessions ------------------------------------------------------

    /// The grant this phone holds now, read from storage: unrevoked and not
    /// lapsed.
    fn active_grant(
        paths: &AppPaths,
        phone_device_key: &[u8; 32],
        now: i64,
    ) -> Refusable<StoredCompanionGrant> {
        storage::unrevoked_companion_grant(paths, &protocol::encode(phone_device_key))
            .map_err(CompanionRefusalV1::storage)?
            .filter(|grant| !lapsed(grant, now))
            .ok_or_else(CompanionRefusalV1::grant_inactive)
    }

    /// Whether an app session is open on this link session now. Events wait
    /// for one: the phone sees nothing without its user.
    /// Whether a phone has an app session open on any link: then it hears
    /// what changes there, and needs no push.
    pub(crate) fn phone_session_open(&self, phone_host_ref: &str, now: i64) -> bool {
        self.links.values().any(|link| {
            link.phone_host_ref == phone_host_ref
                && link
                    .session
                    .as_ref()
                    .is_some_and(|session| session.verified.not_after > now)
        })
    }

    pub(crate) fn session_open(&self, session_pair: &str, now: i64) -> bool {
        self.links
            .get(session_pair)
            .and_then(|link| link.session.as_ref())
            .is_some_and(|session| session.verified.not_after > now)
    }

    /// Opens the phone's app session on this link session. Returns when it
    /// ends here.
    pub(crate) fn open_app_session(
        &mut self,
        paths: &AppPaths,
        session_pair: &str,
        proof: &SessionProofV1,
        now: i64,
    ) -> Refusable<protocol::link::SessionOpenedV1> {
        let link = self
            .links
            .get_mut(session_pair)
            .ok_or_else(CompanionRefusalV1::no_link)?;
        Self::spend_nonce(link, &proof.host_nonce)?;
        let grant = Self::active_grant(paths, &link.phone_device_key, now)?;
        let companion_key = CompanionPublicKey::from_base64(&grant.companion_key)?;
        let verified = protocol::verify_session(
            proof,
            &SessionContext {
                companion_key: &companion_key,
                phone_device_key: &link.phone_device_key,
                host_ref: &self.local_host_ref,
                session_pair,
                host_nonce: &proof.host_nonce,
                now,
            },
        )?;
        let opened = protocol::link::SessionOpenedV1 {
            not_after: verified.not_after,
            grant_id: grant.grant_id.clone(),
            step_up_policy: policy_of(&grant),
        };
        link.session = Some(AppSession {
            grant_id: grant.grant_id.clone(),
            verified,
            attempts: HashSet::new(),
            attempt_order: VecDeque::new(),
            step_up_nonces: HashMap::new(),
        });
        storage::touch_companion_grant(paths, &grant.grant_id, now)
            .map_err(CompanionRefusalV1::storage)?;
        Ok(opened)
    }

    /// A one-shot nonce for one step-up, within an open app session.
    pub(crate) fn issue_step_up_nonce(
        &mut self,
        session_pair: &str,
        now: i64,
    ) -> Refusable<String> {
        let session = self
            .links
            .get_mut(session_pair)
            .ok_or_else(CompanionRefusalV1::no_link)?
            .session
            .as_mut()
            .ok_or_else(CompanionRefusalV1::no_session)?;
        session
            .step_up_nonces
            .retain(|_, expires_at| *expires_at > now);
        if session.step_up_nonces.len() >= MAX_STEP_UP_NONCES {
            return Err(CompanionRefusalV1::new(
                "companion_step_up_capacity",
                "Too many confirmations are pending. Try again.",
            ));
        }
        let nonce = random_id("companion-step-up");
        session
            .step_up_nonces
            .insert(nonce.clone(), now + STEP_UP_NONCE_TTL_SECONDS);
        Ok(nonce)
    }

    /// Checks one request completely, at the moment it arrives. Nothing from
    /// an earlier check is trusted: the grant is read again, the app session
    /// must still be open, and the request must be new, signed and, where the
    /// grant asks, confirmed.
    pub(crate) fn authorize(
        &mut self,
        paths: &AppPaths,
        session_pair: &str,
        request: &CompanionRequestV1,
        now: i64,
    ) -> Refusable<AuthorizedRequestV1> {
        let link = self
            .links
            .get_mut(session_pair)
            .ok_or_else(CompanionRefusalV1::no_link)?;
        let Some(session) = link.session.as_mut() else {
            return Err(CompanionRefusalV1::no_session());
        };
        let grant = match Self::active_grant(paths, &link.phone_device_key, now) {
            Ok(grant) if grant.grant_id == session.grant_id => grant,
            Ok(_) | Err(_) => {
                link.session = None;
                return Err(CompanionRefusalV1::grant_inactive());
            }
        };
        if session.verified.not_after <= now {
            link.session = None;
            return Err(CompanionErrorV1::SessionExpired.into());
        }
        protocol::verify_request(request, &session.verified, session_pair, now)?;
        if session.attempts.contains(&request.attempt_id) {
            return Err(CompanionRefusalV1::new(
                "companion_attempt_repeated",
                "This request was already received. Read the current state instead of sending it again.",
            ));
        }
        let class = request.command.class();
        let policy = policy_of(&grant);
        match (&request.step_up, policy.requires(class)) {
            (None, true) => return Err(CompanionErrorV1::StepUpRequired.into()),
            (None, false) => {}
            (Some(step_up), _) => {
                session
                    .step_up_nonces
                    .retain(|_, expires_at| *expires_at > now);
                if session.step_up_nonces.remove(&step_up.host_nonce).is_none() {
                    return Err(CompanionErrorV1::StepUpExpired.into());
                }
                let companion_key = CompanionPublicKey::from_base64(&grant.companion_key)?;
                protocol::verify_step_up(
                    step_up,
                    &request.command,
                    request.state_version.as_deref(),
                    &StepUpContext {
                        companion_key: &companion_key,
                        grant_id: &grant.grant_id,
                        host_ref: &self.local_host_ref,
                        session_pair,
                        now,
                    },
                )?;
            }
        }
        session.attempts.insert(request.attempt_id.clone());
        session.attempt_order.push_back(request.attempt_id.clone());
        if session.attempt_order.len() > MAX_ATTEMPTS_REMEMBERED {
            if let Some(oldest) = session.attempt_order.pop_front() {
                session.attempts.remove(&oldest);
            }
        }
        storage::touch_companion_grant(paths, &grant.grant_id, now)
            .map_err(CompanionRefusalV1::storage)?;
        Ok(AuthorizedRequestV1 {
            grant_id: grant.grant_id,
            phone_host_ref: link.phone_host_ref.clone(),
            session_pair: session_pair.to_owned(),
            attempt_id: request.attempt_id.clone(),
            state_version: request.state_version.clone(),
            class,
            command: request.command.clone(),
        })
    }
}

#[cfg(test)]
mod tests;
