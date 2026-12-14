//! The Bridge link protocol, as far as a device joining a Host needs it
//! (docs/research/mobile-product-definition.md §7.6).
//!
//! The desktop Host and the phone Companion both use this crate, so each
//! wire format and transcript has one implementation:
//! - `transcript`: what a device identity key signs for the Bridge, and how
//!   it is checked;
//! - `pairing`: SPAKE2 code pairing, the joiner's side and the digests both
//!   sides compute, and the `/join` messages;
//! - `wire`: carrier cards, internet pairing tickets and tunnel headers.
//!
//! Nothing here moves bytes or keeps state: a carrier (iroh today, or any
//! other) carries what these types describe, and authority stays with the
//! Host that checks them.

pub mod pairing;
pub mod transcript;
pub mod wire;

/// Why a link message was refused. The message is safe to show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LinkError(pub &'static str);

impl std::fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for LinkError {}

/// HostRefs are `host:v1:` followed by 64 hex digits.
pub const HOST_REF_PREFIX: &str = "host:v1:";

pub fn is_valid_host_ref(value: &str) -> bool {
    value
        .strip_prefix(HOST_REF_PREFIX)
        .is_some_and(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests;
