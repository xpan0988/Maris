//! Delivery through Apple Push Notification service: token-based
//! authentication (an ES256 JWT from the publisher's .p8 key), HTTP/2, one
//! alert per notice with `mutable-content`, so the app's notification
//! service extension opens the sealed notice and replaces the text.

use std::sync::Mutex;

use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}, Engine as _};
use ring::{
    rand::SystemRandom,
    signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING},
};
use serde_json::{json, Value};

use crate::relay::{DeliveredV1, ForwardV1, TokenV1, FALLBACK_BODY, PLATFORM_TIMEOUT};

const PRODUCTION: &str = "https://api.push.apple.com";
const SANDBOX: &str = "https://api.sandbox.push.apple.com";
/// APNs accepts a token for an hour; a new one is made before that.
const JWT_LIFETIME_SECONDS: i64 = 50 * 60;
/// A notice older than this is not worth showing.
const NOTICE_EXPIRY_SECONDS: i64 = 30 * 60;

pub struct ApnsV1 {
    key: EcdsaKeyPair,
    key_id: String,
    team_id: String,
    topic: String,
    client: reqwest::Client,
    jwt: Mutex<Option<(String, i64)>>,
}

/// One request to APNs, before it is sent.
#[derive(Debug)]
pub struct ApnsRequestV1 {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Value,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0)
}

/// The DER inside a .p8 file (PEM, PKCS#8).
pub fn p8_der(pem: &str) -> Result<Vec<u8>, String> {
    let body: String = pem.lines().filter(|line| !line.starts_with("-----")).map(str::trim).collect();
    STANDARD.decode(body).map_err(|_| "the .p8 key is not PEM".to_owned())
}

impl ApnsV1 {
    pub fn new(p8_pem: &str, key_id: &str, team_id: &str, topic: &str) -> Result<Self, String> {
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &p8_der(p8_pem)?, &SystemRandom::new())
            .map_err(|_| "the .p8 key is not a P-256 key".to_owned())?;
        let client = reqwest::Client::builder()
            .http2_prior_knowledge()
            .timeout(PLATFORM_TIMEOUT)
            .build()
            .map_err(|error| format!("no HTTP client: {error}"))?;
        Ok(Self { key, key_id: key_id.into(), team_id: team_id.into(), topic: topic.into(), client, jwt: Mutex::new(None) })
    }

    /// The provider token: made again before it is an hour old.
    pub fn jwt(&self, now: i64) -> String {
        let mut cached = self.jwt.lock().unwrap();
        if let Some((token, made_at)) = cached.as_ref() {
            if now - made_at < JWT_LIFETIME_SECONDS {
                return token.clone();
            }
        }
        let header = URL_SAFE_NO_PAD.encode(json!({ "alg": "ES256", "kid": self.key_id }).to_string());
        let claims = URL_SAFE_NO_PAD.encode(json!({ "iss": self.team_id, "iat": now }).to_string());
        let signed = format!("{header}.{claims}");
        let signature = self.key.sign(&SystemRandom::new(), signed.as_bytes()).expect("signing");
        let token = format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref()));
        *cached = Some((token.clone(), now));
        token
    }

    pub fn request(&self, token: &TokenV1, forward: &ForwardV1, now: i64) -> ApnsRequestV1 {
        let base = if token.sandbox { SANDBOX } else { PRODUCTION };
        ApnsRequestV1 {
            url: format!("{base}/3/device/{}", token.token),
            headers: vec![
                ("authorization", format!("bearer {}", self.jwt(now))),
                ("apns-topic", self.topic.clone()),
                ("apns-push-type", "alert".into()),
                ("apns-priority", "10".into()),
                ("apns-collapse-id", forward.collapse_id.clone()),
                ("apns-expiration", (now + NOTICE_EXPIRY_SECONDS).to_string()),
            ],
            body: json!({
                "aps": {
                    "alert": { "title": "Maris", "body": FALLBACK_BODY },
                    "mutable-content": 1,
                    "sound": "default",
                },
                "maris": { "notice": forward.sealed_notice },
            }),
        }
    }

    pub async fn deliver(&self, token: &TokenV1, forward: &ForwardV1) -> DeliveredV1 {
        let request = self.request(token, forward, now());
        let mut builder = self.client.post(&request.url).json(&request.body);
        for (name, value) in &request.headers {
            builder = builder.header(*name, value);
        }
        let answer = match builder.send().await {
            Ok(answer) => answer,
            Err(error) => return DeliveredV1::Failed(format!("unreachable: {}", error.without_url())),
        };
        let status = answer.status().as_u16();
        let reason = answer.json::<Value>().await.ok().and_then(|body| body["reason"].as_str().map(str::to_owned)).unwrap_or_default();
        classify(status, &reason)
    }
}

/// What APNs's answer means for the Host.
pub fn classify(status: u16, reason: &str) -> DeliveredV1 {
    match (status, reason) {
        (200, _) => DeliveredV1::Sent,
        (410, _) | (400, "BadDeviceToken") | (400, "DeviceTokenNotForTopic") => DeliveredV1::Gone,
        (status, reason) => DeliveredV1::Failed(format!("{status} {reason}")),
    }
}
