use super::*;

#[test]
fn a_full_ticket_fits_a_qr_code() {
    // The longest ticket a phone accepts still encodes.
    let pairing = CompanionPairingV1 {
        ticket: format!("maris-pair:{}", "A".repeat(2048 - 11)),
        code: "12345678".into(),
        expires_at: 1,
    };
    let shown = shown(pairing).unwrap();
    assert!(shown.qr_svg.starts_with("<?xml") && shown.qr_svg.contains("<svg"));
    assert_eq!(shown.code, "12345678");
}

#[test]
fn no_code_is_shown_without_internet_connectivity() {
    let root = std::env::temp_dir().join(format!("maris_companion_local_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    let host = crate::room_control::runtime_pair_tests::bare_host(&root, "host");
    let refusal = open_pairing(&host).unwrap_err();
    assert!(refusal.message().contains("Connect across the internet"));
    assert!(
        companions(&host).unwrap().pairing.is_none(),
        "no window opens that no phone could reach"
    );
}
