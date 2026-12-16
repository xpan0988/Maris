//! The relay: two endpoints and no memory of who sent what.
//!
//! - `POST /v1/register {platform, token, sandbox}`: a phone registers its
//!   push token and gets back a **send capability**, the token sealed under
//!   this relay's secret. The relay stores nothing; the phone hands the
//!   capability to each Host it wants to hear from.
//! - `POST /v1/send {sendCapability, collapseId, sealedNotice}`: a Host
//!   asks to wake a phone. The relay opens the capability, and forwards the
//!   sealed notice, which it cannot read, to the platform. It answers
//!   `gone` when the platform no longer knows the token.
//!
//! It logs status and counts only: never a token, a capability or a
//! notice.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::post,
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use maris_companion::push::{RelayAnswerV1, RelaySendV1, MAX_CAPABILITY_BYTES, MAX_SEALED_NOTICE_BYTES};
use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN},
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};

use crate::apns::ApnsV1;

const CAPABILITY_AAD: &[u8] = b"maris-push-relay-capability-v1";
const CAPABILITY_PREFIX: &str = "c1.";
const MAX_BODY_BYTES: usize = 8 * 1024;
const MAX_TOKEN_BYTES: usize = 200;
/// The text a phone shows if its extension cannot open the notice.
pub const FALLBACK_BODY: &str = "Something needs you in Maris.";

/// What the relay hands notices to.
pub enum DeliveryV1 {
    Apns(ApnsV1),
    /// Prints one line per notice (platform, sandbox, sizes) and delivers
    /// nothing: for trying a Host against a relay without platform keys.
    Log,
    /// Keeps what it would deliver, for tests.
    #[cfg(test)]
    Recording(std::sync::Mutex<Vec<(TokenV1, ForwardV1)>>),
}

/// A phone's push token, as sealed in a capability.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TokenV1 {
    pub platform: String,
    pub token: String,
    pub sandbox: bool,
}

/// What reaches the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwardV1 {
    pub collapse_id: String,
    pub sealed_notice: String,
}

/// How a delivery ended.
#[derive(Debug, PartialEq, Eq)]
pub enum DeliveredV1 {
    Sent,
    /// The platform no longer knows the token.
    Gone,
    Failed(String),
}

pub struct RelayV1 {
    key: LessSafeKey,
    delivery: DeliveryV1,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RegisterV1 {
    platform: String,
    token: String,
    #[serde(default)]
    sandbox: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RegisteredV1 {
    send_capability: String,
}

#[derive(Debug, Serialize)]
struct ProblemV1 {
    problem: &'static str,
}

type Answer<T> = Result<Json<T>, (StatusCode, Json<ProblemV1>)>;

fn problem<T>(status: StatusCode, problem: &'static str) -> Answer<T> {
    Err((status, Json(ProblemV1 { problem })))
}

impl RelayV1 {
    pub fn new(secret: [u8; 32], delivery: DeliveryV1) -> Self {
        let key = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &secret).expect("a 32-byte key"));
        Self { key, delivery }
    }

    /// Seals a token into a capability only this relay opens.
    pub fn seal(&self, token: &TokenV1) -> String {
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new().fill(&mut nonce).expect("system randomness");
        let mut sealed = serde_json::to_vec(token).expect("a token serializes");
        self.key
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(CAPABILITY_AAD), &mut sealed)
            .expect("sealing");
        let mut bytes = nonce.to_vec();
        bytes.extend_from_slice(&sealed);
        format!("{CAPABILITY_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
    }

    /// Opens a capability this relay sealed; anything else is `None`.
    pub fn open(&self, capability: &str) -> Option<TokenV1> {
        let bytes = URL_SAFE_NO_PAD.decode(capability.strip_prefix(CAPABILITY_PREFIX)?).ok()?;
        if bytes.len() <= NONCE_LEN {
            return None;
        }
        let nonce: [u8; NONCE_LEN] = bytes[..NONCE_LEN].try_into().ok()?;
        let mut body = bytes[NONCE_LEN..].to_vec();
        let opened = self.key.open_in_place(Nonce::assume_unique_for_key(nonce), Aad::from(CAPABILITY_AAD), &mut body).ok()?;
        serde_json::from_slice(opened).ok()
    }

    async fn deliver(&self, token: &TokenV1, forward: ForwardV1) -> DeliveredV1 {
        match &self.delivery {
            DeliveryV1::Apns(apns) => apns.deliver(token, &forward).await,
            DeliveryV1::Log => {
                println!(
                    "notice platform={} sandbox={} sealed_bytes={}",
                    token.platform,
                    token.sandbox,
                    forward.sealed_notice.len()
                );
                DeliveredV1::Sent
            }
            #[cfg(test)]
            DeliveryV1::Recording(recorded) => {
                let gone = token.token.starts_with("gone");
                recorded.lock().unwrap().push((token.clone(), forward));
                if gone { DeliveredV1::Gone } else { DeliveredV1::Sent }
            }
        }
    }
}

fn token_ok(platform: &str, token: &str) -> bool {
    platform == "apns" && !token.is_empty() && token.len() <= MAX_TOKEN_BYTES && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

async fn register(State(relay): State<Arc<RelayV1>>, Json(request): Json<RegisterV1>) -> Answer<RegisteredV1> {
    if !token_ok(&request.platform, &request.token) {
        return problem(StatusCode::BAD_REQUEST, "unsupported_token");
    }
    let token = TokenV1 { platform: request.platform, token: request.token.to_ascii_lowercase(), sandbox: request.sandbox };
    println!("register platform={} sandbox={}", token.platform, token.sandbox);
    Ok(Json(RegisteredV1 { send_capability: relay.seal(&token) }))
}

async fn send(State(relay): State<Arc<RelayV1>>, Json(request): Json<RelaySendV1>) -> Answer<RelayAnswerV1> {
    if request.send_capability.len() > MAX_CAPABILITY_BYTES
        || request.sealed_notice.is_empty()
        || request.sealed_notice.len() > MAX_SEALED_NOTICE_BYTES
        || request.collapse_id.is_empty()
        || request.collapse_id.len() > 64
    {
        return problem(StatusCode::BAD_REQUEST, "malformed");
    }
    let Some(token) = relay.open(&request.send_capability) else {
        return problem(StatusCode::BAD_REQUEST, "unknown_capability");
    };
    let forward = ForwardV1 { collapse_id: request.collapse_id, sealed_notice: request.sealed_notice };
    match relay.deliver(&token, forward).await {
        DeliveredV1::Sent => {
            println!("send status=sent platform={}", token.platform);
            Ok(Json(RelayAnswerV1 { sent: true, gone: false }))
        }
        DeliveredV1::Gone => {
            println!("send status=gone platform={}", token.platform);
            Ok(Json(RelayAnswerV1 { sent: false, gone: true }))
        }
        DeliveredV1::Failed(reason) => {
            println!("send status=failed platform={} reason={reason}", token.platform);
            Err((StatusCode::BAD_GATEWAY, Json(ProblemV1 { problem: "platform_failed" })))
        }
    }
}

pub fn router(relay: Arc<RelayV1>) -> Router {
    Router::new()
        .route("/v1/register", post(register))
        .route("/v1/send", post(send))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(relay)
}

/// How long one platform request may take.
pub const PLATFORM_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(test)]
mod tests;
