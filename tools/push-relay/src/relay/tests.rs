use std::sync::Arc;

use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}, Engine as _};
use maris_companion::push::{collapse_id, new_notification_key, open_notice, seal_notice, PushNoticeV1, RelayAnswerV1};
use ring::{
    rand::SystemRandom,
    signature::{EcdsaKeyPair, KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING},
};
use serde_json::{json, Value};

use super::*;
use crate::apns::{classify, ApnsV1};

const TOKEN: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

async fn running(relay: Arc<RelayV1>) -> String {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router(relay)).await.unwrap() });
    format!("http://{address}")
}

fn recording() -> Arc<RelayV1> {
    Arc::new(RelayV1::new([7u8; 32], DeliveryV1::Recording(Default::default())))
}

fn recorded(relay: &RelayV1) -> Vec<(TokenV1, ForwardV1)> {
    match &relay.delivery {
        DeliveryV1::Recording(recorded) => recorded.lock().unwrap().clone(),
        _ => unreachable!(),
    }
}

async fn post(client: &reqwest::Client, url: String, body: Value) -> (u16, Value) {
    let answer = client.post(url).json(&body).send().await.unwrap();
    (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

fn notice() -> PushNoticeV1 {
    PushNoticeV1 {
        kind: "approval".into(),
        agent: Some("Codex".into()),
        place: Some("scheduler".into()),
        host_name: "Mac".into(),
        host_ref: "host:mac".into(),
        item_id: "approval:task-1".into(),
        at: 1,
    }
}

/// A phone registers its token and gets a capability that says nothing of
/// it; a Host sends a sealed notice with it; the relay hands the platform
/// the token and the notice as it came, which only the phone opens.
#[tokio::test]
async fn a_registered_phone_is_reached_with_its_capability() {
    let relay = recording();
    let base = running(relay.clone()).await;
    let client = reqwest::Client::new();
    let (status, registered) = post(&client, format!("{base}/v1/register"), json!({ "platform": "apns", "token": TOKEN, "sandbox": true })).await;
    assert_eq!(status, 200, "{registered}");
    let capability = registered["sendCapability"].as_str().unwrap().to_owned();
    assert!(!capability.contains(TOKEN) && !capability.contains("apns"), "opaque");

    let key = new_notification_key();
    let sealed = seal_notice(&key, &notice()).unwrap();
    let send = json!({ "sendCapability": capability, "collapseId": collapse_id("host:mac", "approval:task-1"), "sealedNotice": sealed });
    let (status, answer) = post(&client, format!("{base}/v1/send"), send).await;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_value::<RelayAnswerV1>(answer).unwrap(), RelayAnswerV1 { sent: true, gone: false });
    let (token, forward) = recorded(&relay).pop().unwrap();
    assert_eq!(token, TokenV1 { platform: "apns".into(), token: TOKEN.into(), sandbox: true });
    assert_eq!(forward.sealed_notice, sealed, "forwarded as it came");
    assert_eq!(open_notice(&key, &forward.sealed_notice).unwrap(), notice());
}

/// Only what this relay sealed is a capability; a token the platform no
/// longer knows is answered `gone`; malformed and oversized asks are
/// refused before anything is delivered.
#[tokio::test]
async fn the_relay_reaches_only_tokens_it_sealed() {
    let relay = recording();
    let base = running(relay.clone()).await;
    let client = reqwest::Client::new();
    let sealed = seal_notice(&new_notification_key(), &notice()).unwrap();
    let send = |capability: String| json!({ "sendCapability": capability, "collapseId": "c", "sealedNotice": sealed });

    let other = RelayV1::new([9u8; 32], DeliveryV1::Log);
    let foreign = other.seal(&TokenV1 { platform: "apns".into(), token: TOKEN.into(), sandbox: false });
    let (status, answer) = post(&client, format!("{base}/v1/send"), send(foreign)).await;
    assert_eq!((status, answer["problem"].as_str()), (400, Some("unknown_capability")));
    let mine = relay.seal(&TokenV1 { platform: "apns".into(), token: TOKEN.into(), sandbox: false });
    let mut bytes = URL_SAFE_NO_PAD.decode(mine.strip_prefix("c1.").unwrap()).unwrap();
    bytes[20] ^= 1;
    let tampered = format!("c1.{}", URL_SAFE_NO_PAD.encode(bytes));
    assert_eq!(post(&client, format!("{base}/v1/send"), send(tampered)).await.0, 400);

    let gone = relay.seal(&TokenV1 { platform: "apns".into(), token: format!("gone{}", &TOKEN[4..]), sandbox: false });
    let (status, answer) = post(&client, format!("{base}/v1/send"), send(gone)).await;
    assert_eq!((status, answer["gone"].as_bool()), (200, Some(true)));

    let (status, _) = post(&client, format!("{base}/v1/register"), json!({ "platform": "apns", "token": "not hex" })).await;
    assert_eq!(status, 400);
    let (status, _) = post(&client, format!("{base}/v1/register"), json!({ "platform": "fcm", "token": TOKEN })).await;
    assert_eq!(status, 400, "only APNs so far");
    let (status, _) = post(&client, format!("{base}/v1/register"), json!({ "platform": "apns", "token": TOKEN, "name": "x" })).await;
    assert_eq!(status, 422, "an extra field");
    let huge = json!({ "sendCapability": mine, "collapseId": "c", "sealedNotice": "x".repeat(9000) });
    assert_eq!(post(&client, format!("{base}/v1/send"), huge).await.0, 413);
    let long_notice = json!({ "sendCapability": mine, "collapseId": "c", "sealedNotice": "x".repeat(3000) });
    assert_eq!(post(&client, format!("{base}/v1/send"), long_notice).await.0, 400);
    assert_eq!(recorded(&relay).len(), 1, "only the gone token was tried");
}

fn test_apns() -> (ApnsV1, Vec<u8>) {
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
    let public = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng).unwrap().public_key().as_ref().to_vec();
    let pem = format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", STANDARD.encode(pkcs8.as_ref()));
    (ApnsV1::new(&pem, "KEY123", "TEAM456", "org.maris.app").unwrap(), public)
}

/// What goes to APNs: the device's own endpoint (sandbox or production), a
/// provider token signed with the .p8 key, the collapse id, an alert that
/// the extension may replace, and the sealed notice as it came.
#[test]
fn an_apns_request_carries_a_signed_token_and_the_sealed_notice() {
    let (apns, public) = test_apns();
    let token = TokenV1 { platform: "apns".into(), token: TOKEN.into(), sandbox: true };
    let forward = ForwardV1 { collapse_id: "collapse-1".into(), sealed_notice: "SEALED".into() };
    let request = apns.request(&token, &forward, 1_800_000_000);
    assert_eq!(request.url, format!("https://api.sandbox.push.apple.com/3/device/{TOKEN}"));
    let production = apns.request(&TokenV1 { sandbox: false, ..token.clone() }, &forward, 1_800_000_000);
    assert!(production.url.starts_with("https://api.push.apple.com/3/device/"));
    let header = |name: &str| request.headers.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone()).unwrap();
    assert_eq!(header("apns-topic"), "org.maris.app");
    assert_eq!(header("apns-push-type"), "alert");
    assert_eq!(header("apns-collapse-id"), "collapse-1");
    assert_eq!(request.body["aps"]["mutable-content"], 1);
    assert_eq!(request.body["aps"]["alert"]["body"], FALLBACK_BODY);
    assert_eq!(request.body["maris"]["notice"], "SEALED");

    // The provider token verifies with the key's public half.
    let jwt = header("authorization").strip_prefix("bearer ").unwrap().to_owned();
    let parts: Vec<&str> = jwt.split('.').collect();
    let decoded = |part: &str| serde_json::from_slice::<Value>(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap();
    assert_eq!(decoded(parts[0]), json!({ "alg": "ES256", "kid": "KEY123" }));
    assert_eq!(decoded(parts[1]), json!({ "iss": "TEAM456", "iat": 1_800_000_000 }));
    let signature = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public)
        .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
        .unwrap();
    assert_eq!(apns.jwt(1_800_000_000 + 49 * 60), jwt, "kept for 50 minutes");
    assert_ne!(apns.jwt(1_800_000_000 + 51 * 60), jwt, "then made again");
}

#[test]
fn an_apns_answer_says_sent_gone_or_failed() {
    assert_eq!(classify(200, ""), DeliveredV1::Sent);
    assert_eq!(classify(410, "Unregistered"), DeliveredV1::Gone);
    assert_eq!(classify(400, "BadDeviceToken"), DeliveredV1::Gone);
    assert_eq!(classify(403, "InvalidProviderToken"), DeliveredV1::Failed("403 InvalidProviderToken".into()));
    assert!(ApnsV1::new("not a key", "k", "t", "b").is_err());
}
