//! The app session on a link: what the phone may do once its user is there.
//!
//! - **Enroll** asks the Host to make this phone its Companion; the Host's
//!   user grants it there, comparing the Companion key's fingerprint.
//! - **Open** makes a fresh in-memory session key, certifies it with the
//!   Companion key (Face ID on a phone) and proves it to the Host. The
//!   shell drops the session when the phone locks or after 5 minutes in the
//!   background; the Host ends it when the link ends or the certificate
//!   lapses.
//! - **Request** signs each command with the session key, under a fresh
//!   attempt id and the state version the user saw. Where the Host's
//!   step-up policy asks, the Companion key confirms that exact action
//!   over a one-shot nonce first.
//! - **Files** move in bounded chunks over the same link, checked whole
//!   against the digest the request signed.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::Value;

use maris_companion::{
    certificate_message, enrollment_message, link::CallV1, link::ChunkAtV1, link::ChunkV1, link::SessionOpenedV1,
    link::TRANSFER_CHUNK_BYTES, step_up_message, CompanionCommandV1, CompanionErrorV1, EnrollmentV1,
    SessionCertificateV1, SessionKeyPair, StepUpV1, SESSION_SCHEMA,
};

use crate::{
    keys::{CompanionKey, PhoneKeysV1, Presence},
    link::HostLink,
    PhoneErrorV1, Result,
};

/// An open app session on one link. Dropping it ends it on the phone.
pub struct AppSessionV1 {
    key: SessionKeyPair,
    opened: SessionOpenedV1,
    session_pair: String,
    host_ref: String,
}

impl AppSessionV1 {
    pub fn opened(&self) -> &SessionOpenedV1 {
        &self.opened
    }

    /// Whether the user must confirm `command` with the Companion key at
    /// this Host.
    pub fn needs_confirmation(&self, command: &CompanionCommandV1) -> bool {
        self.opened.step_up_policy.requires(command.class())
    }
}

/// An item fetched from the Host: its view, and its text or bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchedV1 {
    pub item: Value,
    pub content: FetchedContentV1,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchedContentV1 {
    Text(String),
    File(Vec<u8>),
}

fn refused(error: CompanionErrorV1) -> PhoneErrorV1 {
    PhoneErrorV1::Refused { code: error.code().into(), message: error.message().into() }
}

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name].as_str().ok_or_else(|| PhoneErrorV1::Malformed(format!("no {name} in the answer")))
}

impl HostLink {
    fn session_pair(&self) -> &str {
        &self.linked().session_pair
    }

    fn host_ref(&self) -> &str {
        &self.linked().pin.peer_host_ref
    }

    async fn nonce(&self) -> Result<String> {
        let answer = self.call(CallV1::Nonce).await?;
        field(&answer, "nonce").map(str::to_owned)
    }

    /// Asks this Host to make the phone its Companion. Grants nothing: the
    /// Host's user decides there. `label` is what they see; the answer
    /// names the waiting enrollment. (The enrollment's notification key is
    /// a fresh one the Host does not use: notifications are sealed with the
    /// key `SetPush` gives.)
    pub async fn enroll(&self, keys: &PhoneKeysV1, companion: &dyn CompanionKey, label: &str) -> Result<Value> {
        let nonce = self.nonce().await?;
        let message = enrollment_message(self.host_ref(), &keys.device().public_key(), self.session_pair(), &nonce);
        let enrollment = EnrollmentV1 {
            companion_key: STANDARD.encode(companion.public_key()),
            notification_key: maris_companion::push::new_notification_key(),
            label: label.to_owned(),
            signature: STANDARD.encode(companion.sign(&message, Presence::Enroll)?),
        };
        self.call(CallV1::Enroll(enrollment)).await
    }

    /// Opens the app session for `lifetime_seconds` (the Host caps it at 12
    /// hours). The Companion key signs the session's certificate, so on a
    /// phone this is the Face ID that opens the app.
    pub async fn open_session(
        &self,
        keys: &PhoneKeysV1,
        companion: &dyn CompanionKey,
        lifetime_seconds: i64,
    ) -> Result<AppSessionV1> {
        let key = SessionKeyPair::generate().map_err(|_| PhoneErrorV1::Key("no session key".into()))?;
        let device_key = keys.device().public_key();
        let session_key = key.public_key();
        let issued_at = crate::now();
        let not_after = issued_at + lifetime_seconds.clamp(60, maris_companion::MAX_SESSION_SECONDS);
        let certificate = SessionCertificateV1 {
            schema: SESSION_SCHEMA.into(),
            phone_device_key: STANDARD.encode(device_key),
            session_key: STANDARD.encode(session_key),
            issued_at,
            not_after,
            signature: STANDARD.encode(companion.sign(&certificate_message(&device_key, &session_key, issued_at, not_after), Presence::Session)?),
        };
        let nonce = self.nonce().await?;
        let proof = key.prove(certificate, self.host_ref(), self.session_pair(), &nonce);
        let answer = self.call(CallV1::OpenSession(proof)).await?;
        let opened: SessionOpenedV1 =
            serde_json::from_value(answer).map_err(|_| PhoneErrorV1::Malformed("the opened session".into()))?;
        Ok(AppSessionV1 { key, opened, session_pair: self.session_pair().to_owned(), host_ref: self.host_ref().to_owned() })
    }

    /// One command. `state_version` is the version of what the user saw
    /// when acting (`None` for reads and for commands that carry none).
    /// `confirm` is the Companion key, given when `needs_confirmation`
    /// says so; on a phone, using it is the Face ID for this action.
    pub async fn request(
        &self,
        session: &AppSessionV1,
        command: CompanionCommandV1,
        state_version: Option<&str>,
        confirm: Option<&dyn CompanionKey>,
    ) -> Result<Value> {
        if session.session_pair != self.session_pair() {
            return Err(refused(CompanionErrorV1::SessionProofInvalid));
        }
        let step_up = match (session.needs_confirmation(&command), confirm) {
            (false, _) => None,
            (true, None) => return Err(refused(CompanionErrorV1::StepUpRequired)),
            (true, Some(companion)) => {
                let answer = self.call(CallV1::StepUpNonce).await?;
                let nonce = field(&answer, "nonce")?.to_owned();
                let signed_at = crate::now();
                let message = step_up_message(
                    &session.opened.grant_id,
                    &session.host_ref,
                    &session.session_pair,
                    &command,
                    state_version,
                    &nonce,
                    signed_at,
                );
                Some(StepUpV1 { host_nonce: nonce, signed_at, signature: STANDARD.encode(companion.sign(&message, Presence::StepUp)?) })
            }
        };
        let attempt_id = crate::random_id("attempt");
        let request = session.key.sign_request(&session.session_pair, &attempt_id, state_version, command, step_up);
        self.call(CallV1::Request(request)).await
    }

    /// Sends a file to the Host: announces it (signed, with its digest),
    /// then its bytes. It lands in the Host's Inbox only whole and
    /// matching.
    pub async fn share_file(
        &self,
        session: &AppSessionV1,
        confirm: Option<&dyn CompanionKey>,
        name: &str,
        mime_type: &str,
        bytes: &[u8],
        copy_to_clipboard: bool,
    ) -> Result<Value> {
        let command = CompanionCommandV1::ShareFile {
            name: name.to_owned(),
            mime_type: mime_type.to_owned(),
            size: bytes.len() as u64,
            blake3: blake3::hash(bytes).to_hex().to_string(),
            copy_to_clipboard,
        };
        let announced = self.request(session, command, None, confirm).await?;
        let transfer_id = field(&announced, "transferId")?.to_owned();
        let mut last = announced;
        for (index, chunk) in bytes.chunks(TRANSFER_CHUNK_BYTES).enumerate() {
            let chunk = ChunkV1 {
                transfer_id: transfer_id.clone(),
                offset: (index * TRANSFER_CHUNK_BYTES) as u64,
                bytes: STANDARD.encode(chunk),
            };
            last = self.call(CallV1::Upload(chunk)).await?;
        }
        Ok(last)
    }

    /// Fetches an item the Host holds for this phone: text at once, a file
    /// chunk by chunk, checked against its digest.
    pub async fn fetch_shared(&self, session: &AppSessionV1, item_id: &str) -> Result<FetchedV1> {
        let command = CompanionCommandV1::FetchShared { item_id: item_id.to_owned() };
        let answer = self.request(session, command, None, None).await?;
        let item = answer["item"].clone();
        if let Some(text) = answer["text"].as_str() {
            return Ok(FetchedV1 { item, content: FetchedContentV1::Text(text.to_owned()) });
        }
        let transfer_id = field(&answer, "transferId")?.to_owned();
        let size = item["size"].as_u64().ok_or_else(|| PhoneErrorV1::Malformed("no size".into()))?;
        let mut bytes = Vec::with_capacity(size.min(64 * 1024 * 1024) as usize);
        loop {
            let at = ChunkAtV1 { transfer_id: transfer_id.clone(), offset: bytes.len() as u64 };
            let part = self.call(CallV1::Download(at)).await?;
            let chunk = STANDARD
                .decode(field(&part, "bytes")?)
                .map_err(|_| PhoneErrorV1::Malformed("a part of the file".into()))?;
            if chunk.is_empty() || bytes.len() as u64 + chunk.len() as u64 > size {
                return Err(PhoneErrorV1::Malformed("a part of the file".into()));
            }
            bytes.extend_from_slice(&chunk);
            if part["done"].as_bool() == Some(true) {
                break;
            }
        }
        let expected = field(&item, "blake3")?;
        if bytes.len() as u64 != size || !blake3::hash(&bytes).to_hex().eq_ignore_ascii_case(expected) {
            return Err(PhoneErrorV1::Malformed("the file does not match what the computer said it sent".into()));
        }
        Ok(FetchedV1 { item, content: FetchedContentV1::File(bytes) })
    }
}
