//! Reaching a Host across the internet: the phone's iroh endpoint.
//!
//! The phone only dials. Its endpoint key is the carrier key the Host pins
//! when it pairs, and it accepts nothing. It reaches a Host's carrier key
//! as the desktop does: a direct path where one exists, else the relay
//! named in the Host's card, which carries only encrypted bytes.

use std::{
    pin::Pin,
    str::FromStr,
    task::{Context, Poll},
};

use iroh::{
    endpoint::{presets, Connection},
    Endpoint, EndpointAddr, PublicKey, RelayMap, RelayMode, RelayUrl, SecretKey,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use maris_link::wire::CarrierCardV1;

use crate::{keys::PhoneKeysV1, link::LinkStreamV1, PhoneErrorV1, Result};

/// The carrier's name in tickets and cards.
pub const CARRIER: &str = "iroh";
/// The protocol every Maris carrier connection speaks (the desktop's
/// `connectivity::iroh_carrier`).
const ALPN: &[u8] = b"pastey/bridge-tunnel/1";

/// Which relays the phone uses to find a Host it cannot reach directly.
#[derive(Clone, Debug)]
pub enum RelaysV1 {
    /// n0's public relays, and n0's DNS to find a Host whose relay moved.
    Public,
    /// One relay the user runs.
    Own(String),
    /// None: direct addresses only (tests on one machine).
    None,
}

pub struct Dialer {
    endpoint: Endpoint,
}

impl Dialer {
    pub async fn start(keys: &PhoneKeysV1, relays: RelaysV1) -> Result<Self> {
        let builder = Endpoint::builder(presets::Minimal).secret_key(SecretKey::from_bytes(&keys.carrier_seed()));
        let builder = match relays {
            RelaysV1::Public => builder
                .relay_mode(RelayMode::Default)
                .address_lookup(iroh::address_lookup::PkarrResolver::n0_dns())
                .address_lookup(iroh::address_lookup::DnsAddressLookup::n0_dns()),
            RelaysV1::Own(url) => {
                let url = RelayUrl::from_str(&url).map_err(|_| PhoneErrorV1::Network("the relay address is not a URL".into()))?;
                builder.relay_mode(RelayMode::Custom(RelayMap::from(url)))
            }
            RelaysV1::None => builder.relay_mode(RelayMode::Disabled),
        };
        let endpoint = builder.bind().await.map_err(|error| PhoneErrorV1::Network(error.to_string()))?;
        Ok(Self { endpoint })
    }

    /// The phone's carrier key, as a Host sees it.
    pub fn carrier_key(&self) -> String {
        self.endpoint.id().to_string()
    }

    /// A stream to the Host a card names, for `HostLink::pair` or
    /// `HostLink::reconnect`.
    pub async fn open(&self, card: &CarrierCardV1) -> Result<LinkStreamV1> {
        if card.carrier != CARRIER {
            return Err(PhoneErrorV1::Network("this phone cannot reach that kind of connection".into()));
        }
        let id = PublicKey::from_str(&card.endpoint_id).map_err(|_| PhoneErrorV1::Malformed("the carrier key".into()))?;
        let mut addr = EndpointAddr::new(id);
        if let Some(relay) = card.relay_url.as_deref().and_then(|url| RelayUrl::from_str(url).ok()) {
            addr = addr.with_relay_url(relay);
        }
        for direct in card.direct_addrs.iter().filter_map(|addr| addr.parse().ok()) {
            addr = addr.with_ip_addr(direct);
        }
        let connection =
            self.endpoint.connect(addr, ALPN).await.map_err(|error| PhoneErrorV1::Network(error.to_string()))?;
        let (send, recv) = connection.open_bi().await.map_err(|error| PhoneErrorV1::Network(error.to_string()))?;
        Ok(LinkStreamV1 {
            reader: Box::new(Held { inner: recv, _connection: connection.clone() }),
            writer: Box::new(Held { inner: send, _connection: connection }),
        })
    }

    pub async fn close(&self) {
        self.endpoint.close().await
    }
}

/// A stream that keeps its connection open as long as it lives.
struct Held<T> {
    inner: T,
    _connection: Connection,
}

impl<T: AsyncRead + Unpin> AsyncRead for Held<T> {
    fn poll_read(mut self: Pin<&mut Self>, context: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(context, buf)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Held<T> {
    fn poll_write(mut self: Pin<&mut Self>, context: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(context, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(context)
    }
}
