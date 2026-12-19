//! What crosses a carrier: the card a peer pins to reach a device, the
//! ticket that starts pairing across the internet, and the header that opens
//! every tunnel stream. Carriers authenticate keys; these say what to reach
//! and what a stream is for.

use std::net::SocketAddr;

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::pairing::PairQuery;
use crate::LinkError;

pub const CARD_SCHEMA: &str = "pastey-carrier-card-v1";
pub const TUNNEL_PROTOCOL: &str = "pastey-bridge-tunnel-v1";
pub const MAX_HEADER_BYTES: usize = 1024;
/// A reconnect query or offer framed on a tunnel stream.
pub const MAX_RECONNECT_MESSAGE_BYTES: usize = 16 * 1024;
pub const MAX_ENDPOINT_ID_CHARS: usize = 128;
const MAX_RELAY_URL_CHARS: usize = 512;
pub const MAX_DIRECT_ADDRS: usize = 8;

pub const TICKET_PREFIX: &str = "maris-pair:";
pub const TICKET_SCHEMA: &str = "pastey-pair-ticket-v1";
const MAX_TICKET_CHARS: usize = 2048;

const INVALID_CARD: LinkError = LinkError("Invalid carrier card.");
const INVALID_HEADER: LinkError = LinkError("Invalid tunnel header.");
const INVALID_TICKET: LinkError = LinkError("That is not a Maris pairing ticket.");

/// What a peer pins to reach this device across networks: which carrier,
/// this device's key in it, and hints where to find it. Hints only: the key
/// is what the carrier authenticates.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CarrierCardV1 {
    pub schema_version: String,
    pub carrier: String,
    pub endpoint_id: String,
    #[serde(default)]
    pub relay_url: Option<String>,
    #[serde(default)]
    pub direct_addrs: Vec<String>,
}

/// Checks a card from a peer. `known_carriers` are the carriers this build
/// can dial.
pub fn validate_card(card: &CarrierCardV1, known_carriers: &[&str]) -> Result<(), LinkError> {
    if card.schema_version != CARD_SCHEMA
        || !known_carriers.contains(&card.carrier.as_str())
        || card.endpoint_id.is_empty()
        || card.endpoint_id.len() > MAX_ENDPOINT_ID_CHARS
        || !card
            .endpoint_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        || card.direct_addrs.len() > MAX_DIRECT_ADDRS
        || card
            .direct_addrs
            .iter()
            .any(|addr| addr.parse::<SocketAddr>().is_err())
    {
        return Err(INVALID_CARD);
    }
    if let Some(relay) = &card.relay_url {
        if relay.len() > MAX_RELAY_URL_CHARS
            || !relay.starts_with("https://")
            || relay.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(INVALID_CARD);
        }
    }
    Ok(())
}

/// The first bytes of every tunnel stream: what it is for, and for which
/// Bridge. Nothing else may follow on a stream than what `kind` names.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TunnelHeaderV1 {
    pub protocol: String,
    pub kind: TunnelKind,
    pub bridge_id: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TunnelKind {
    /// Raw bytes to and from the Bridge's room server (its HTTP).
    Room,
    /// One reconnect query and its signed offer, as LAN discovery carries.
    Reconnect,
    /// One pairing query and its code-confirmed offer, through an internet
    /// pairing window; `bridge_id` carries the window's ticket id.
    Pair,
    /// A phone's companion link: pairing (`bridge_id` is the companion
    /// pairing ticket) or a paired phone coming back (`bridge_id` is
    /// `maris_companion::link::COMPANION_ROOM`), then the Companion protocol.
    Companion,
}

impl TunnelHeaderV1 {
    pub fn new(kind: TunnelKind, bridge_id: impl Into<String>) -> Self {
        Self {
            protocol: TUNNEL_PROTOCOL.into(),
            kind,
            bridge_id: bridge_id.into(),
        }
    }

    /// The header as it goes on the stream: a big-endian u16 length, then
    /// its JSON.
    pub fn encode(&self) -> Result<Vec<u8>, LinkError> {
        let body = serde_json::to_vec(self).map_err(|_| INVALID_HEADER)?;
        if body.is_empty() || body.len() > MAX_HEADER_BYTES {
            return Err(INVALID_HEADER);
        }
        let mut framed = (body.len() as u16).to_be_bytes().to_vec();
        framed.extend_from_slice(&body);
        Ok(framed)
    }

    /// Checks a header's announced length before its body is read.
    pub fn check_length(length: [u8; 2]) -> Result<usize, LinkError> {
        let length = u16::from_be_bytes(length) as usize;
        if length == 0 || length > MAX_HEADER_BYTES {
            return Err(INVALID_HEADER);
        }
        Ok(length)
    }

    /// Reads a header's body, refusing any other protocol or a bad Bridge id.
    pub fn decode(body: &[u8]) -> Result<Self, LinkError> {
        let header: Self = serde_json::from_slice(body).map_err(|_| INVALID_HEADER)?;
        if header.protocol != TUNNEL_PROTOCOL
            || header.bridge_id.is_empty()
            || header.bridge_id.len() > 128
        {
            return Err(INVALID_HEADER);
        }
        Ok(header)
    }
}

/// A device pairing across the internet asks through this: its SPAKE2
/// query, and its own carrier card, which must be the key it connected
/// with. The Host pins the card only once the pairing completes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairRequestV1 {
    pub query: PairQuery,
    pub card: CarrierCardV1,
}

/// What a Bridge's creator shares, beside its pairing code, to pair across
/// the internet: its carrier card and the window's random id. Not secret:
/// it admits nothing without the code.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairTicketV1 {
    pub schema_version: String,
    pub ticket: String,
    pub card: CarrierCardV1,
}

/// The ticket as a person copies it or a QR code carries it.
pub fn encode_ticket(ticket: &PairTicketV1) -> Result<String, LinkError> {
    let json = serde_json::to_vec(ticket).map_err(|_| INVALID_TICKET)?;
    Ok(format!(
        "{TICKET_PREFIX}{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json)
    ))
}

/// Between a ticket and the pairing code in what a phone scans.
const SCAN_CODE_MARK: char = '#';

/// What a Host's QR code carries for a phone: the ticket, then the pairing
/// code, so a scan pairs without typing. The code admits the pairing, so
/// the QR code is shown only beside it, on the screen that already shows
/// the code; the ticket alone, copied as text, still needs the code typed.
pub fn encode_scan(ticket_text: &str, code: &str) -> String {
    format!("{ticket_text}{SCAN_CODE_MARK}{code}")
}

/// Splits what a phone scanned or pasted into the ticket and the pairing
/// code it carries, if any (`#` is outside the ticket's alphabet).
pub fn split_scan(text: &str) -> (&str, Option<&str>) {
    match text.trim().split_once(SCAN_CODE_MARK) {
        Some((ticket, code)) => {
            let code = code.trim();
            (ticket.trim(), (!code.is_empty()).then_some(code))
        }
        None => (text.trim(), None),
    }
}

/// Reads a ticket as the other device shows it.
pub fn parse_pair_ticket(text: &str, known_carriers: &[&str]) -> Result<PairTicketV1, LinkError> {
    let encoded = text
        .trim()
        .strip_prefix(TICKET_PREFIX)
        .ok_or(INVALID_TICKET)?;
    if encoded.len() > MAX_TICKET_CHARS {
        return Err(INVALID_TICKET);
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| INVALID_TICKET)?;
    let ticket: PairTicketV1 = serde_json::from_slice(&bytes).map_err(|_| INVALID_TICKET)?;
    if ticket.schema_version != TICKET_SCHEMA
        || ticket.ticket.is_empty()
        || ticket.ticket.len() > 64
        || !ticket.ticket.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(INVALID_TICKET);
    }
    validate_card(&ticket.card, known_carriers).map_err(|_| INVALID_TICKET)?;
    Ok(ticket)
}

/// A message on a tunnel stream after its header: a big-endian u32 length,
/// then the bytes.
pub fn frame(bytes: &[u8]) -> Vec<u8> {
    let mut framed = (bytes.len() as u32).to_be_bytes().to_vec();
    framed.extend_from_slice(bytes);
    framed
}

/// Checks a message's announced length against the limit the reader sets.
pub fn check_frame_length(length: [u8; 4], max: usize) -> Result<usize, LinkError> {
    let length = u32::from_be_bytes(length) as usize;
    if length > max {
        return Err(LinkError("Tunnel message is too large."));
    }
    Ok(length)
}
