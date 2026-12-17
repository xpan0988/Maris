use maris_companion::CompanionPublicKey;
use maris_link::transcript::{verify_bridge_transcript, TranscriptSigner};

use crate::{CompanionKey, PhoneKeysV1, Presence, SoftwareCompanionKey};

#[test]
fn the_phones_keys_come_back_as_they_were_stored_and_name_it_as_a_host_would() {
    let keys = PhoneKeysV1::generate().unwrap();
    let stored = keys.to_stored();
    let again = PhoneKeysV1::from_stored(&stored).unwrap();
    assert_eq!(again, keys);
    assert_eq!(again.device().public_key(), keys.device().public_key());
    assert_eq!(again.carrier_seed(), keys.carrier_seed());
    let host_ref = keys.host_ref();
    assert!(host_ref.starts_with("host:v1:") && host_ref.len() == 8 + 64);
    assert_ne!(PhoneKeysV1::generate().unwrap().host_ref(), host_ref);
    assert!(!format!("{keys:?}").contains(&stored[40..60]), "Debug shows no secret");
    assert!(PhoneKeysV1::from_stored("{}").is_err());
    assert!(PhoneKeysV1::from_stored(&stored.replace("maris-phone-keys-v1", "maris-phone-keys-v0")).is_err());
}

#[test]
fn the_device_key_signs_transcripts_the_host_verifies_and_the_companion_key_signs_as_a_host_checks() {
    let device = PhoneKeysV1::generate().unwrap().device();
    let digest = [7u8; 32];
    let signature = device.sign_bridge_transcript("join", &digest);
    assert!(verify_bridge_transcript(&TranscriptSigner::public_key(&device), "join", &digest, &signature));

    let companion = SoftwareCompanionKey::generate().unwrap();
    let public = CompanionPublicKey::from_x963(&companion.public_key()).unwrap();
    public.verify(b"message", &companion.sign(b"message", Presence::StepUp).unwrap()).unwrap();
    assert!(public.verify(b"other", &companion.sign(b"message", Presence::StepUp).unwrap()).is_err());
    let back = SoftwareCompanionKey::from_pkcs8(companion.pkcs8()).unwrap();
    assert_eq!(back.public_key(), companion.public_key());
    assert_eq!(companion.fingerprint().unwrap(), public.fingerprint());
}
