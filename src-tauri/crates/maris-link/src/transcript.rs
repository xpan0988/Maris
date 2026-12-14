//! What a device identity key (Ed25519) signs for the Bridge: a purpose and
//! a 32-byte digest under one domain, so a signature for one purpose never
//! verifies for another.

use ring::signature::{Ed25519KeyPair, UnparsedPublicKey, ED25519};

const BRIDGE_AUTH_DOMAIN: &[u8] = b"pastey-bridge-auth-v1\0";

pub fn bridge_transcript_message(purpose: &str, digest: &[u8; 32]) -> Vec<u8> {
    let mut message = BRIDGE_AUTH_DOMAIN.to_vec();
    message.extend_from_slice(&(purpose.len() as u64).to_be_bytes());
    message.extend_from_slice(purpose.as_bytes());
    message.extend_from_slice(digest);
    message
}

pub fn sign_bridge_transcript(key_pair: &Ed25519KeyPair, purpose: &str, digest: &[u8; 32]) -> [u8; 64] {
    let mut signature = [0u8; 64];
    signature.copy_from_slice(key_pair.sign(&bridge_transcript_message(purpose, digest)).as_ref());
    signature
}

/// Verifies a signature made by `sign_bridge_transcript`.
pub fn verify_bridge_transcript(public_key: &[u8; 32], purpose: &str, digest: &[u8; 32], signature: &[u8]) -> bool {
    signature.len() == 64
        && UnparsedPublicKey::new(&ED25519, public_key)
            .verify(&bridge_transcript_message(purpose, digest), signature)
            .is_ok()
}

/// A device identity that can sign Bridge transcripts: the desktop's
/// `DeviceIdentity`, or the phone's.
pub trait TranscriptSigner {
    fn public_key(&self) -> [u8; 32];
    fn sign_bridge_transcript(&self, purpose: &str, digest: &[u8; 32]) -> [u8; 64];
}
