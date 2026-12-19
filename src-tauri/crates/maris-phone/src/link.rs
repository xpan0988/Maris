//! The link to one Host: one stream, proved both ways, then calls and the
//! Host's events.
//!
//! The phone writes the tunnel header, then runs the pairing (first time,
//! with the code the Host shows) or the reconnect (a Host it pinned) of
//! `maris_companion::link`. Once proved, one task reads the Host's frames:
//! each reply goes to the call that waits for it, each event to
//! `next_event`. When the stream ends every waiting call fails with
//! `Closed`; nothing is sent again by itself.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

use maris_companion::link::{
    CallV1, HostFrameV1, LinkCallV1, LinkEventV1, LinkJoinedV1, LinkOfferV1, LinkedHostV1, OutcomeV1, PairingClient,
    PhoneV1, ReconnectClient, COMPANION_ROOM, MAX_LINK_FRAME_BYTES,
};
use maris_link::{
    pairing::BridgePeerPin,
    wire::{check_frame_length, frame, CarrierCardV1, PairTicketV1, TunnelHeaderV1, TunnelKind},
};

use crate::{keys::PhoneKeysV1, PhoneErrorV1, Result};

/// How long the proofs may take.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a call may wait for its reply. Reads that open many session
/// files can be slow; nothing on the Host waits on the phone meanwhile.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// Events kept for the shell before the oldest are dropped; each only says
/// "read again", so dropping some loses nothing.
const EVENT_BACKLOG: usize = 16;

pub type Reader = Box<dyn AsyncRead + Send + Unpin>;
pub type Writer = Box<dyn AsyncWrite + Send + Unpin>;

/// A byte stream to a Host's carrier key, before anything is written.
pub struct LinkStreamV1 {
    pub reader: Reader,
    pub writer: Writer,
}

/// A Host this phone paired with: what it keeps to come back.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairedHostV1 {
    pub host_ref: String,
    /// The Host's device identity key, base64, pinned at pairing.
    pub device_key: String,
    /// The Host's name, as it gave it.
    pub device_name: String,
    /// Where its carrier was when the phone last reached it.
    pub card: CarrierCardV1,
}

impl PairedHostV1 {
    fn pin(&self) -> Result<BridgePeerPin> {
        let key: [u8; 32] = STANDARD
            .decode(&self.device_key)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| PhoneErrorV1::Malformed("the stored Host key".into()))?;
        Ok(BridgePeerPin { peer_host_ref: self.host_ref.clone(), peer_device_public_key: key })
    }
}

/// Reads a pairing ticket pasted as text. `carriers`: the carriers this
/// build can dial.
pub fn parse_ticket(text: &str, carriers: &[&str]) -> Result<PairTicketV1> {
    maris_link::wire::parse_pair_ticket(text, carriers).map_err(|error| PhoneErrorV1::Malformed(error.to_string()))
}

/// Reads what was scanned or pasted: the ticket, and the pairing code when
/// it came with it (a Host's QR code carries both, a pasted ticket only
/// itself).
pub fn parse_scan(text: &str, carriers: &[&str]) -> Result<(PairTicketV1, Option<String>)> {
    let (ticket, code) = maris_link::wire::split_scan(text);
    Ok((parse_ticket(ticket, carriers)?, code.map(str::to_owned)))
}

async fn read_frame<T: DeserializeOwned>(reader: &mut Reader, wait: Option<Duration>) -> Result<T> {
    let read = async {
        let mut length = [0u8; 4];
        reader.read_exact(&mut length).await.map_err(|_| PhoneErrorV1::Closed)?;
        let length =
            check_frame_length(length, MAX_LINK_FRAME_BYTES).map_err(|error| PhoneErrorV1::Malformed(error.to_string()))?;
        let mut bytes = vec![0u8; length];
        reader.read_exact(&mut bytes).await.map_err(|_| PhoneErrorV1::Closed)?;
        serde_json::from_slice(&bytes).map_err(|_| PhoneErrorV1::Malformed("a link frame".into()))
    };
    match wait {
        Some(wait) => tokio::time::timeout(wait, read).await.map_err(|_| PhoneErrorV1::Timeout)?,
        None => read.await,
    }
}

async fn write_frame(writer: &mut Writer, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| PhoneErrorV1::Malformed("a call".into()))?;
    writer.write_all(&frame(&bytes)).await.map_err(|_| PhoneErrorV1::Closed)?;
    writer.flush().await.map_err(|_| PhoneErrorV1::Closed)
}

async fn write_header(writer: &mut Writer, bridge_id: &str) -> Result<()> {
    let header = TunnelHeaderV1::new(TunnelKind::Companion, bridge_id)
        .encode()
        .map_err(|error| PhoneErrorV1::Malformed(error.to_string()))?;
    writer.write_all(&header).await.map_err(|_| PhoneErrorV1::Closed)
}

type Waiting = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<OutcomeV1>>>>>;

/// An open, proved link to one Host.
pub struct HostLink {
    linked: LinkedHostV1,
    writer: tokio::sync::Mutex<Writer>,
    /// `None` once the stream ended.
    waiting: Waiting,
    next_id: AtomicU64,
    events: tokio::sync::Mutex<mpsc::Receiver<LinkEventV1>>,
    reading: JoinHandle<()>,
}

impl Drop for HostLink {
    fn drop(&mut self) {
        self.reading.abort();
    }
}

impl HostLink {
    /// Pairs with the Host a ticket names, with the code it shows. The
    /// stream must reach the ticket's carrier key. Returns the open link
    /// and what to keep to come back.
    pub async fn pair(
        stream: LinkStreamV1,
        ticket: &PairTicketV1,
        code: &str,
        keys: &PhoneKeysV1,
        phone_carrier_key: &str,
        device_name: &str,
    ) -> Result<(Self, PairedHostV1)> {
        let LinkStreamV1 { mut reader, mut writer } = stream;
        let host_ref = keys.host_ref();
        let device = keys.device();
        let me = PhoneV1 { host_ref: &host_ref, device_name, carrier_key: phone_carrier_key };
        write_header(&mut writer, &ticket.ticket).await?;
        let mut client = PairingClient::new(code, &ticket.card.endpoint_id, phone_carrier_key);
        write_frame(&mut writer, &client.open()).await?;
        let offer: LinkOfferV1 = read_frame(&mut reader, Some(HANDSHAKE_TIMEOUT)).await?;
        let pending = client.join(&offer, &me, &device)?;
        write_frame(&mut writer, &pending.request).await?;
        let joined: LinkJoinedV1 = read_frame(&mut reader, Some(HANDSHAKE_TIMEOUT)).await?;
        let linked = pending.finish(&joined)?;
        let paired = PairedHostV1 {
            host_ref: linked.pin.peer_host_ref.clone(),
            device_key: STANDARD.encode(linked.pin.peer_device_public_key),
            device_name: linked.device_name.clone(),
            card: ticket.card.clone(),
        };
        Ok((Self::serve(reader, writer, linked), paired))
    }

    /// Comes back to a Host this phone paired with. The stream must reach
    /// `host.card`'s carrier key.
    pub async fn reconnect(
        stream: LinkStreamV1,
        host: &PairedHostV1,
        keys: &PhoneKeysV1,
        phone_carrier_key: &str,
        device_name: &str,
    ) -> Result<Self> {
        let LinkStreamV1 { mut reader, mut writer } = stream;
        let host_ref = keys.host_ref();
        let device = keys.device();
        let me = PhoneV1 { host_ref: &host_ref, device_name, carrier_key: phone_carrier_key };
        write_header(&mut writer, COMPANION_ROOM).await?;
        let client = ReconnectClient::new(host.pin()?, &host_ref, &host.card.endpoint_id, phone_carrier_key);
        write_frame(&mut writer, &client.open()).await?;
        let offer: LinkOfferV1 = read_frame(&mut reader, Some(HANDSHAKE_TIMEOUT)).await?;
        let pending = client.join(&offer, &me, &device)?;
        write_frame(&mut writer, &pending.request).await?;
        let joined: LinkJoinedV1 = read_frame(&mut reader, Some(HANDSHAKE_TIMEOUT)).await?;
        let linked = pending.finish(&joined)?;
        Ok(Self::serve(reader, writer, linked))
    }

    fn serve(mut reader: Reader, writer: Writer, linked: LinkedHostV1) -> Self {
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let (events_sender, events) = mpsc::channel(EVENT_BACKLOG);
        let reading = {
            let waiting = waiting.clone();
            tokio::spawn(async move {
                loop {
                    match read_frame::<HostFrameV1>(&mut reader, None).await {
                        Ok(HostFrameV1::Reply { id, outcome }) => {
                            let sender = waiting.lock().expect("not poisoned").as_mut().and_then(|calls| calls.remove(&id));
                            if let Some(sender) = sender {
                                let _ = sender.send(outcome);
                            }
                        }
                        Ok(HostFrameV1::Event { event }) => {
                            // A full backlog already says "read again".
                            let _ = events_sender.try_send(event);
                        }
                        Err(_) => break,
                    }
                }
                // Every call still waiting learns the link ended.
                waiting.lock().expect("not poisoned").take();
            })
        };
        Self {
            linked,
            writer: tokio::sync::Mutex::new(writer),
            waiting,
            next_id: AtomicU64::new(1),
            events: tokio::sync::Mutex::new(events),
            reading,
        }
    }

    /// The Host as proved on this link, and the link session's name.
    pub fn linked(&self) -> &LinkedHostV1 {
        &self.linked
    }

    pub fn is_closed(&self) -> bool {
        self.waiting.lock().expect("not poisoned").is_none()
    }

    /// One call and its answer. A refusal is `PhoneErrorV1::Refused`.
    pub async fn call(&self, call: CallV1) -> Result<serde_json::Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, answer) = oneshot::channel();
        match self.waiting.lock().expect("not poisoned").as_mut() {
            Some(calls) => calls.insert(id, sender),
            None => return Err(PhoneErrorV1::Closed),
        };
        let written = write_frame(&mut *self.writer.lock().await, &LinkCallV1 { id, call }).await;
        if let Err(error) = written {
            if let Some(calls) = self.waiting.lock().expect("not poisoned").as_mut() {
                calls.remove(&id);
            }
            return Err(error);
        }
        let outcome = match tokio::time::timeout(CALL_TIMEOUT, answer).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => return Err(PhoneErrorV1::Closed),
            Err(_) => {
                if let Some(calls) = self.waiting.lock().expect("not poisoned").as_mut() {
                    calls.remove(&id);
                }
                return Err(PhoneErrorV1::Timeout);
            }
        };
        match outcome {
            OutcomeV1::Ok { value } => Ok(value),
            OutcomeV1::Refused { code, message } => Err(PhoneErrorV1::Refused { code, message }),
        }
    }

    /// The next thing the Host said changed, or `None` once the link ended.
    pub async fn next_event(&self) -> Option<LinkEventV1> {
        self.events.lock().await.recv().await
    }

    /// Ends the link: the Host closes the app session on it.
    pub async fn close(&self) {
        let _ = self.writer.lock().await.shutdown().await;
    }
}
