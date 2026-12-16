use super::*;

fn notice() -> PushNoticeV1 {
    PushNoticeV1 {
        kind: "approval".into(),
        agent: Some("Codex".into()),
        place: Some("scheduler".into()),
        host_name: "Mac".into(),
        host_ref: "host:mac".into(),
        item_id: "approval:task-1".into(),
        at: 1_800_000_000,
    }
}

/// Only the phone's notification key opens what the Host sealed; anything
/// altered or truncated does not open, and two seals of one notice differ.
#[test]
fn a_notice_opens_only_with_its_key_and_intact() {
    let key = new_notification_key();
    let sealed = seal_notice(&key, &notice()).unwrap();
    assert_eq!(open_notice(&key, &sealed).unwrap(), notice());
    assert_ne!(seal_notice(&key, &notice()).unwrap(), sealed, "a fresh nonce each time");
    assert_eq!(open_notice(&new_notification_key(), &sealed), Err(NoticeErrorV1::NotOpened));

    let mut bytes = STANDARD.decode(&sealed).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    assert_eq!(open_notice(&key, &STANDARD.encode(&bytes)), Err(NoticeErrorV1::NotOpened));
    assert_eq!(open_notice(&key, &STANDARD.encode(&bytes[..10])), Err(NoticeErrorV1::Malformed));
    bytes[0] = 2;
    assert_eq!(open_notice(&key, &STANDARD.encode(&bytes)), Err(NoticeErrorV1::Malformed), "another version");
    assert_eq!(seal_notice("short", &notice()), Err(NoticeErrorV1::BadKey));
    assert!(!sealed.contains("scheduler") && !sealed.contains("Codex"), "nothing in the clear");
}

#[test]
fn a_notice_reads_as_one_line_and_opens_at_its_item() {
    assert_eq!(notice().line(), "Codex waits for your approval in scheduler · Mac");
    let link = notice().deep_link();
    assert_eq!(link, format!("maris://host/host:mac/item/{}", collapse_id("host:mac", "approval:task-1")));
    assert!(!link.contains("task-1"), "no internal identifier");
    let shared = PushNoticeV1 { kind: "shared".into(), agent: None, place: None, ..notice() };
    assert_eq!(shared.line(), "Something was sent to this phone · Mac");
}

#[test]
fn a_push_target_names_a_secure_relay_and_a_real_key() {
    let target = |url: &str| PushTargetV1 {
        relay_url: url.into(),
        send_capability: "sealed-token".into(),
        notification_key: new_notification_key(),
    };
    assert!(target("https://push.example.org").valid());
    assert!(target("https://push.example.org:8443/maris").valid());
    assert!(target("http://127.0.0.1:9000").valid(), "a relay beside the Host");
    assert!(target("http://[::1]:9000").valid());
    assert!(!target("http://push.example.org").valid(), "plain http elsewhere");
    assert!(!target("https://user@push.example.org").valid());
    assert!(!target("ftp://push.example.org").valid());
    assert!(!target("https://").valid());
    let mut short_key = target("https://push.example.org");
    short_key.notification_key = STANDARD.encode([0u8; 16]);
    assert!(!short_key.valid());
    let mut long_capability = target("https://push.example.org");
    long_capability.send_capability = "x".repeat(MAX_CAPABILITY_BYTES + 1);
    assert!(!long_capability.valid());
    let wire = serde_json::json!({ "relayUrl": "https://push.example.org", "sendCapability": "c", "notificationKey": new_notification_key(), "token": "t" });
    assert!(serde_json::from_value::<PushTargetV1>(wire).is_err(), "an extra field is refused");
}

#[test]
fn a_collapse_id_is_stable_per_item() {
    let id = collapse_id("host:mac", "approval:task-1");
    assert_eq!(id.len(), 32);
    assert_eq!(id, collapse_id("host:mac", "approval:task-1"));
    assert_ne!(id, collapse_id("host:windows", "approval:task-1"));
}
