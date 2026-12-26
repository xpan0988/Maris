//! The Host's end of the companion link (docs/research/mobile-product-definition.md
//! §7.3): a phone's stream through the carrier, from its first query to the
//! end of its link session.
//!
//! The proofs are the Bridge's (`maris_link::pairing`), checked by the same
//! functions the Bridge uses; the messages and the phone's side are in
//! `maris_companion::link`. What this adds is the Host's state around them:
//! - pairing answers only the open window the ticket names, one guess per
//!   query, and pins the one phone that proves the code, then closes;
//! - a reconnect is answered only for the carrier key a paired phone came
//!   from, and only that phone's pinned device key can complete it;
//! - each proof is bound to the companion room and to both carrier keys,
//!   and its challenge lives only as long as this stream;
//! - once proved, the stream carries calls to `CompanionService`, which
//!   re-checks the grant, the app session and the request for every one.
//!
//! Pairing grants nothing: a paired phone can ask to enroll, and only this
//! Host's user makes it a Companion.

use std::{sync::Arc, time::Duration};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use maris_companion::link::{
    carrier_binding, session_pair, CallV1, HostFrameV1, LinkCallV1, LinkEventV1, LinkJoinedV1,
    LinkOfferV1, LinkOpenV1, LinkRefusalV1, OutcomeV1, COMPANION_ROOM, MAX_LINK_FRAME_BYTES,
};
use maris_link::pairing::{
    decode_32, host_pair_offer, pair_ack, random_32, reconnect_ack, sign_reconnect_offer,
    valid_request_id, verify_pair_join, verify_reconnect_join, JoinRoomRequest, JoinRoomResponse,
    OfferedRoom, PairQuery, ReconnectChallenge, ReconnectQuery, PROTOCOL,
};
use maris_link::wire::{check_frame_length, frame, PairTicketV1, TICKET_SCHEMA};

use super::{CompanionPairingV1, CompanionRefusalV1};
use crate::{
    bridge_auth::local_device_identity,
    connectivity::{self, CarrierStream},
    error::{AppError, AppResult},
    host_identity::HostRef,
    host_runtime::HostRuntime as AppState,
    logging,
    storage::{self, StoredCompanionDevice},
};

/// How long each handshake message may take to arrive.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
/// A link with no call for this long is closed; the phone opens another.
const IDLE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const MAX_DEVICE_NAME_CHARS: usize = 80;
/// How often an open app session's attention list is compared with what
/// the phone was last told.
const ATTENTION_TICK: Duration = Duration::from_secs(2);

/// Opens a pairing window for a phone and returns what this Host shows: a
/// ticket naming this Host's carrier key, and the code.
pub(crate) fn open_companion_pairing(state: &AppState) -> AppResult<CompanionPairingV1> {
    // The card first: no window opens that no phone could reach.
    pairing_ticket(state, "")?;
    let (ticket, code, expires_at) = state.companion.lock().open_pairing(storage::now_ts());
    Ok(CompanionPairingV1 {
        ticket: pairing_ticket(state, &ticket)?,
        code,
        expires_at,
    })
}

/// The pairing window still open, as it was shown.
pub(crate) fn shown_companion_pairing(state: &AppState) -> Option<CompanionPairingV1> {
    let (ticket, code, expires_at) = state.companion.lock().pairing_shown(storage::now_ts())?;
    Some(CompanionPairingV1 {
        ticket: pairing_ticket(state, &ticket).ok()?,
        code,
        expires_at,
    })
}

/// The ticket a phone scans: the window's id with this Host's carrier card.
fn pairing_ticket(state: &AppState, ticket: &str) -> AppResult<String> {
    let card = connectivity::local_card(state).ok_or_else(|| {
        AppError::InvalidInput(
            "Turn on Connect across the internet on this computer to pair a phone.".into(),
        )
    })?;
    Ok(maris_link::wire::encode_ticket(&PairTicketV1 {
        schema_version: TICKET_SCHEMA.into(),
        ticket: ticket.into(),
        card,
    })?)
}

/// Whether the carrier should let `remote_id` finish its handshake: a
/// paired phone's key, or any key while a pairing window is open.
pub(crate) fn admits(state: &AppState, carrier: &str, remote_id: &str) -> bool {
    state.companion.lock().pairing_open(storage::now_ts())
        || storage::companion_device_by_carrier(&state.paths, carrier, remote_id)
            .is_ok_and(|device| device.is_some())
}

type Reader = Box<dyn AsyncRead + Send + Unpin>;
type Writer = Box<dyn AsyncWrite + Send + Unpin>;

async fn read_frame<T: DeserializeOwned>(
    stream: &mut CarrierStream,
    wait: Duration,
) -> AppResult<Option<T>> {
    read_from(&mut stream.reader, wait).await
}

async fn write_frame(stream: &mut CarrierStream, value: &impl Serialize) -> AppResult<()> {
    write_to(&mut stream.writer, value).await
}

async fn read_from<T: DeserializeOwned>(
    reader: &mut Reader,
    wait: Duration,
) -> AppResult<Option<T>> {
    let read = async {
        let mut length = [0u8; 4];
        match reader.read_exact(&mut length).await {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(error) => return Err(error.into()),
        }
        let mut bytes = vec![0u8; check_frame_length(length, MAX_LINK_FRAME_BYTES)?];
        reader.read_exact(&mut bytes).await?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| AppError::InvalidInput("Invalid companion link message.".into()))
    };
    tokio::time::timeout(wait, read)
        .await
        .map_err(|_| AppError::Timeout("The phone stopped answering.".into()))?
}

async fn write_to(writer: &mut Writer, value: &impl Serialize) -> AppResult<()> {
    writer
        .write_all(&frame(&serde_json::to_vec(value)?))
        .await?;
    writer.flush().await?;
    Ok(())
}

/// A phone proved on this stream.
struct ProvedPhone {
    phone_host_ref: String,
    device_key: [u8; 32],
    session_pair: String,
}

/// Serves one companion stream. `ticket_or_room` is the tunnel header's
/// Bridge id: the pairing ticket, or `COMPANION_ROOM` for a reconnect.
pub(crate) async fn serve(
    state: &Arc<AppState>,
    carrier: &'static str,
    remote_id: &str,
    mut stream: CarrierStream,
    ticket_or_room: &str,
) -> AppResult<()> {
    let local = connectivity::local_card(state)
        .ok_or_else(|| AppError::Network("Internet connectivity is off on this device.".into()))?;
    let binding = carrier_binding(&local.endpoint_id, remote_id);
    let Some(open) = read_frame::<LinkOpenV1>(&mut stream, HANDSHAKE_TIMEOUT).await? else {
        return Ok(());
    };
    let proved = match open {
        LinkOpenV1::Pair { query } => {
            let carrier_pair = format!("{}|{remote_id}", local.endpoint_id);
            pair(
                state,
                carrier,
                remote_id,
                &mut stream,
                ticket_or_room,
                &query,
                &binding,
                &carrier_pair,
            )
            .await?
        }
        LinkOpenV1::Reconnect { query } if ticket_or_room == COMPANION_ROOM => {
            reconnect(state, carrier, remote_id, &mut stream, &query, &binding).await?
        }
        LinkOpenV1::Reconnect { .. } => None,
    };
    let Some(phone) = proved else {
        let _ = stream.writer.shutdown().await;
        return Ok(());
    };
    logging::write_transfer_line("[pastey companion] event=link_opened");
    state.companion.lock().link_opened(
        &phone.session_pair,
        phone.device_key,
        &phone.phone_host_ref,
    );
    let CarrierStream { reader, mut writer } = stream;
    let result = serve_calls(
        state,
        reader,
        &mut writer,
        &phone.session_pair,
        &phone.phone_host_ref,
    )
    .await;
    state.companion.lock().link_closed(&phone.session_pair);
    super::items::link_closed(&phone.session_pair);
    let _ = writer.shutdown().await;
    logging::write_transfer_line("[pastey companion] event=link_closed");
    result
}

fn offered_room<'a>(
    binding: &'a str,
    device_name: &'a str,
    host_ref: &'a str,
    expires_at: i64,
) -> OfferedRoom<'a> {
    OfferedRoom {
        room_id: COMPANION_ROOM,
        port: 0,
        expires_at,
        transport_public_key: binding,
        device_name,
        host_ref,
    }
}

/// The phone's `/join` must be for this link: the same carrier binding, no
/// port, and a HostRef that is a phone's, not this Host's.
fn join_matches_link(state: &AppState, request: &JoinRoomRequest, binding: &str) -> Option<String> {
    let host_ref = request.host_ref.as_deref()?;
    let phone = HostRef::parse_peer(host_ref, &state.local_host_ref).ok()?;
    (request.port == 0
        && request.transport_public_key == binding
        && !request.device_name.trim().is_empty()
        && request.device_name.chars().count() <= MAX_DEVICE_NAME_CHARS)
        .then(|| phone.as_str().to_owned())
}

fn joined(state: &AppState, binding: &str, ack: maris_link::pairing::JoinAck) -> LinkJoinedV1 {
    LinkJoinedV1::Joined {
        response: JoinRoomResponse {
            device_name: crate::transfer::device_name(),
            expires_at: 0,
            transport_public_key: binding.to_owned(),
            host_ref: Some(state.local_host_ref.as_str().to_owned()),
            auth: Some(ack),
        },
    }
}

#[allow(clippy::too_many_arguments)]
async fn pair(
    state: &Arc<AppState>,
    carrier: &'static str,
    remote_id: &str,
    stream: &mut CarrierStream,
    ticket: &str,
    query: &PairQuery,
    binding: &str,
    carrier_pair: &str,
) -> AppResult<Option<ProvedPhone>> {
    let msg_a = STANDARD
        .decode(&query.pake)
        .ok()
        .filter(|msg| msg.len() == 33);
    let well_formed = query.kind == "pair_query"
        && query.protocol == PROTOCOL
        && valid_request_id(&query.request_id);
    let answer = match msg_a {
        Some(msg_a) if well_formed => state
            .companion
            .lock()
            .answer_pairing(ticket, storage::now_ts())
            .map(|answer| (msg_a, answer)),
        _ => None,
    };
    let Some((msg_a, (code, expires_at))) = answer else {
        write_frame(
            stream,
            &LinkOfferV1::Refused(LinkRefusalV1::new(
                "companion_pairing_closed",
                "This computer is not showing that pairing code any more. Show a new one and scan it again.",
            )),
        )
        .await?;
        return Ok(None);
    };
    let identity = local_device_identity(state)?;
    let device_name = crate::transfer::device_name();
    let room = offered_room(
        binding,
        &device_name,
        state.local_host_ref.as_str(),
        expires_at,
    );
    let Some(pairing) = host_pair_offer(
        query,
        &msg_a,
        &code,
        &room,
        &identity.public_key(),
        Some(carrier_pair),
    ) else {
        write_frame(stream, &LinkOfferV1::Refused(LinkRefusalV1::not_proved())).await?;
        return Ok(None);
    };
    write_frame(
        stream,
        &LinkOfferV1::Pair {
            offer: pairing.offer.clone(),
        },
    )
    .await?;
    let Some(request) = read_frame::<JoinRoomRequest>(stream, HANDSHAKE_TIMEOUT).await? else {
        return Ok(None);
    };
    let proof = verify_pair_join(&pairing.offer_digest, &pairing.keys, &request).ok();
    let phone_host_ref = join_matches_link(state, &request, binding);
    let (Some((device_key, join_digest)), Some(phone_host_ref)) = (proof, phone_host_ref) else {
        write_frame(stream, &LinkJoinedV1::Refused(LinkRefusalV1::not_proved())).await?;
        return Ok(None);
    };
    let now = storage::now_ts();
    storage::pin_companion_device(
        &state.paths,
        &StoredCompanionDevice {
            phone_host_ref: phone_host_ref.clone(),
            phone_device_key: STANDARD.encode(device_key),
            carrier: carrier.to_owned(),
            carrier_key: remote_id.to_owned(),
            device_name: request.device_name.trim().to_owned(),
            paired_at: now,
        },
    )?;
    // One code pairs one phone.
    state.companion.lock().close_pairing();
    logging::write_transfer_line("[pastey companion] event=phone_paired");
    write_frame(
        stream,
        &joined(
            state,
            binding,
            pair_ack(&pairing.keys, &join_digest, &identity),
        ),
    )
    .await?;
    Ok(Some(ProvedPhone {
        phone_host_ref,
        device_key,
        session_pair: session_pair(&join_digest),
    }))
}

async fn reconnect(
    state: &Arc<AppState>,
    carrier: &'static str,
    remote_id: &str,
    stream: &mut CarrierStream,
    query: &ReconnectQuery,
    binding: &str,
) -> AppResult<Option<ProvedPhone>> {
    let device = storage::companion_device_by_carrier(&state.paths, carrier, remote_id)?;
    let device_key = device
        .as_ref()
        .and_then(|device| decode_32(&device.phone_device_key));
    let client_nonce = decode_32(&query.nonce);
    let (Some(device), Some(device_key), Some(client_nonce)) = (device, device_key, client_nonce)
    else {
        write_frame(
            stream,
            &LinkOfferV1::Refused(LinkRefusalV1::new(
                "companion_not_paired",
                "This computer does not know this phone any more. Pair it again.",
            )),
        )
        .await?;
        return Ok(None);
    };
    if query.kind != "reconnect_query"
        || query.protocol != PROTOCOL
        || !valid_request_id(&query.request_id)
        || query.room_id != COMPANION_ROOM
        || query.requester_host_ref != device.phone_host_ref
    {
        write_frame(stream, &LinkOfferV1::Refused(LinkRefusalV1::not_proved())).await?;
        return Ok(None);
    }
    let identity = local_device_identity(state)?;
    let device_name = crate::transfer::device_name();
    let room = offered_room(binding, &device_name, state.local_host_ref.as_str(), 0);
    let server_nonce = random_32();
    let offer = sign_reconnect_offer(query, &client_nonce, &server_nonce, &room, &identity);
    write_frame(stream, &LinkOfferV1::Reconnect { offer }).await?;
    let Some(request) = read_frame::<JoinRoomRequest>(stream, HANDSHAKE_TIMEOUT).await? else {
        return Ok(None);
    };
    let challenge = ReconnectChallenge {
        room_id: COMPANION_ROOM,
        request_id: &query.request_id,
        client_nonce: &client_nonce,
        server_nonce: &server_nonce,
        responder_transport_key: binding,
    };
    let digest = verify_reconnect_join(&challenge, &request, &device_key).ok();
    let same_phone = join_matches_link(state, &request, binding)
        .is_some_and(|phone| phone == device.phone_host_ref);
    let Some(digest) = digest.filter(|_| same_phone) else {
        write_frame(stream, &LinkJoinedV1::Refused(LinkRefusalV1::not_proved())).await?;
        return Ok(None);
    };
    write_frame(
        stream,
        &joined(state, binding, reconnect_ack(&digest, &identity)),
    )
    .await?;
    Ok(Some(ProvedPhone {
        phone_host_ref: device.phone_host_ref,
        device_key,
        session_pair: session_pair(&digest),
    }))
}

/// Answers the phone's calls in order and, while its app session is open,
/// tells it when the attention list moves. Calls are read on their own task,
/// so an event never interrupts a half-read call.
/// How many of one phone's calls the Host answers at once.
const CALLS_AT_ONCE: usize = 4;

async fn serve_calls(
    state: &Arc<AppState>,
    mut reader: Reader,
    writer: &mut Writer,
    session_pair: &str,
    phone_host_ref: &str,
) -> AppResult<()> {
    let (calls_sender, mut calls) = tokio::sync::mpsc::channel(8);
    let reading = tokio::spawn(async move {
        loop {
            let next = read_from::<LinkCallV1>(&mut reader, IDLE_TIMEOUT).await;
            let ended = !matches!(next, Ok(Some(_)));
            if calls_sender.send(next).await.is_err() || ended {
                break;
            }
        }
    });
    let mut tick = tokio::time::interval(ATTENTION_TICK);
    let mut told: Option<String> = None;
    let mut told_shared: Option<String> = None;
    // Calls are answered side by side, a few at a time, each reply naming
    // its call: a slow read (the Agents' model catalogs start the Agents)
    // does not hold up the quick ones behind it.
    let mut answering: tokio::task::JoinSet<(u64, OutcomeV1)> = tokio::task::JoinSet::new();
    let result = loop {
        tokio::select! {
            Some(done) = answering.join_next(), if !answering.is_empty() => {
                let Ok((id, outcome)) = done else { continue };
                if let Err(error) = write_to(writer, &HostFrameV1::Reply { id, outcome }).await {
                    break Err(error);
                }
            }
            next = calls.recv(), if answering.len() < CALLS_AT_ONCE => match next {
                Some(Ok(Some(call))) => {
                    // Some reads open the Agents' session files: off the
                    // link's task.
                    let (runtime, pair) = (state.clone(), session_pair.to_owned());
                    let id = call.id;
                    answering.spawn(async move {
                        let answered = tokio::task::spawn_blocking(move || answer(&runtime, &pair, call.call)).await;
                        let outcome = match answered {
                            Ok(Ok(value)) => OutcomeV1::Ok { value },
                            Ok(Err(refusal)) => OutcomeV1::Refused { code: refusal.code.to_owned(), message: refusal.message },
                            Err(_) => OutcomeV1::Refused {
                                code: "companion_command_refused".to_owned(),
                                message: "This computer could not answer. Try again.".to_owned(),
                            },
                        };
                        (id, outcome)
                    });
                }
                Some(Ok(None)) | None => break Ok(()),
                Some(Err(error)) => break Err(error),
            },
            _ = tick.tick() => {
                if let Some(version) = attention_moved(state, session_pair, &mut told) {
                    let event = HostFrameV1::Event { event: LinkEventV1::AttentionChanged { version } };
                    if let Err(error) = write_to(writer, &event).await {
                        break Err(error);
                    }
                }
                if let Some(version) = shared_moved(state, session_pair, phone_host_ref, &mut told_shared) {
                    let event = HostFrameV1::Event { event: LinkEventV1::SharedChanged { version } };
                    if let Err(error) = write_to(writer, &event).await {
                        break Err(error);
                    }
                }
            }
        }
    };
    reading.abort();
    answering.abort_all();
    result
}

/// The attention list's version, when an app session is open and it moved
/// since the phone was last told.
fn attention_moved(
    state: &AppState,
    session_pair: &str,
    told: &mut Option<String>,
) -> Option<String> {
    let now = storage::now_ts();
    if !state.companion.lock().session_open(session_pair, now) {
        *told = None;
        return None;
    }
    let version = super::attention::attention(state, now).version;
    (told.as_deref() != Some(version.as_str())).then(|| {
        *told = Some(version.clone());
        version
    })
}

/// What this Host holds for the phone and has from it, when an app session
/// is open and it moved since the phone was last told.
fn shared_moved(
    state: &AppState,
    session_pair: &str,
    phone_host_ref: &str,
    told: &mut Option<String>,
) -> Option<String> {
    if !state
        .companion
        .lock()
        .session_open(session_pair, storage::now_ts())
    {
        *told = None;
        return None;
    }
    let version = super::items::shared_version(state, phone_host_ref)?;
    (told.as_deref() != Some(version.as_str())).then(|| {
        *told = Some(version.clone());
        version
    })
}

fn answer(
    state: &Arc<AppState>,
    session_pair: &str,
    call: CallV1,
) -> Result<serde_json::Value, CompanionRefusalV1> {
    let now = storage::now_ts();
    let paths = &state.paths;
    let authorized = {
        let mut companion = state.companion.lock();
        match call {
            CallV1::Nonce => {
                return companion
                    .issue_nonce(session_pair)
                    .map(|nonce| json!({ "nonce": nonce }))
            }
            CallV1::Enroll(enrollment) => {
                return companion
                    .receive_enrollment(session_pair, &enrollment, now)
                    .map(|pending| json!(pending))
            }
            CallV1::OpenSession(proof) => {
                return companion
                    .open_app_session(paths, session_pair, &proof, now)
                    .map(|opened| json!(opened))
            }
            CallV1::StepUpNonce => {
                return companion
                    .issue_step_up_nonce(session_pair, now)
                    .map(|nonce| json!({ "nonce": nonce }))
            }
            CallV1::Request(request) => companion.authorize(paths, session_pair, &request, now)?,
            CallV1::Upload(chunk) => {
                drop(companion);
                return super::items::upload(state, session_pair, &chunk);
            }
            CallV1::Download(at) => {
                drop(companion);
                return super::items::download(state, session_pair, &at);
            }
        }
    };
    super::dispatch::dispatch(state, authorized)
}

#[cfg(test)]
mod tests;
