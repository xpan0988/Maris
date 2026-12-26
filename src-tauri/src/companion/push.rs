//! The Host's push sender (docs/research/mobile-product-definition.md §7.5):
//! tells a Companion phone that is closed that something needs it.
//!
//! - The phone turns it on with `SetPush`, giving its relay, the send
//!   capability the relay sealed, and a notification key for this Host.
//!   The key is kept sealed with the master key. The target ends with the
//!   grant, and the phone or the desk can turn it off.
//! - What is told: each item that newly appears in the attention list
//!   (`request`, `approval`, `finished`, `failed`, `unknown`) and each item
//!   this Host newly holds for that phone (`shared`). Each once, with a
//!   collapse id per item; never while the phone has an app session open
//!   here (it hears the link's events then, so what waits then counts as
//!   told, and an item that comes as the phone leaves is still told); at most
//!   `NOTICES_PER_MINUTE` a minute per phone, the rest a minute later.
//!   What waited when push was turned on, or when this Host started, is
//!   not told again.
//! - What goes out: a notice sealed under the phone's key (kind, Agent,
//!   Place name, this Host, the item id; never content), posted to the
//!   relay with the capability. The relay answering `gone` ends the target.
//!
//! A notice decides nothing; acting means opening the app.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, LazyLock},
    time::Duration,
};

use parking_lot::Mutex;
use serde_json::{json, Value};

use maris_companion::push::{
    collapse_id, seal_notice, PushNoticeV1, PushTargetV1, RelayAnswerV1, RelaySendV1,
};

use crate::{
    config, crypto,
    error::{AppError, AppResult},
    host_runtime::HostRuntime as AppState,
    logging,
    storage::{self, StoredCompanionPush},
};

/// How often the sender looks for something new to tell.
const PUSH_TICK: Duration = Duration::from_secs(3);
const NOTICES_PER_MINUTE: usize = 6;
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// What one phone was told, in memory: the items it heard about, and when.
#[derive(Default)]
struct ToldV1 {
    seeded: bool,
    items: HashSet<String>,
    sent_at: VecDeque<i64>,
}

static TOLD: LazyLock<Mutex<HashMap<String, ToldV1>>> = LazyLock::new(Default::default);

/// One item that may be told.
#[derive(Clone, Debug)]
struct ItemV1 {
    id: String,
    kind: String,
    agent: Option<String>,
    place: Option<String>,
}

/// One notice to send.
#[derive(Clone, Debug)]
pub(crate) struct OutgoingV1 {
    grant_id: String,
    relay_url: String,
    pub(crate) send: RelaySendV1,
}

/// `SetPush`: the phone turns this Host's notifications on, or off.
pub(crate) fn set(
    state: &AppState,
    grant_id: &str,
    target: Option<&PushTargetV1>,
) -> AppResult<Value> {
    let stored = match target {
        Some(target) => {
            let key = config::master_key(&state.config.read())?;
            let (sealed_key, sealed_key_nonce) =
                crypto::wrap_bytes(target.notification_key.as_bytes(), &key)?;
            Some(StoredCompanionPush {
                grant_id: grant_id.to_owned(),
                relay_url: target.relay_url.trim_end_matches('/').to_owned(),
                send_capability: target.send_capability.clone(),
                sealed_key,
                sealed_key_nonce,
                set_at: storage::now_ts(),
            })
        }
        None => None,
    };
    storage::set_companion_push(&state.paths, grant_id, stored.as_ref())?;
    // Turned on or off, it starts from what waits now.
    TOLD.lock().remove(grant_id);
    Ok(json!({ "push": stored.is_some() }))
}

/// The desk turns a phone's notifications off.
pub(crate) fn turn_off(state: &AppState, grant_id: &str) -> AppResult<()> {
    storage::set_companion_push(&state.paths, grant_id, None)?;
    TOLD.lock().remove(grant_id);
    Ok(())
}

/// The relay a grant's notifications go through, for the desk.
pub(crate) fn relays(state: &AppState) -> HashMap<String, String> {
    storage::companion_push_targets(&state.paths)
        .unwrap_or_default()
        .into_iter()
        .map(|target| (target.grant_id, relay_label(&target.relay_url)))
        .collect()
}

fn relay_label(url: &str) -> String {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or(url)
        .to_owned()
}

/// What may be told to `phone_host_ref` now.
fn items(state: &AppState, phone_host_ref: &str, attention: &[ItemV1]) -> Vec<ItemV1> {
    let mut items = attention.to_vec();
    let held =
        storage::list_companion_items(&state.paths, Some(phone_host_ref)).unwrap_or_default();
    items.extend(
        held.into_iter()
            .filter(|item| item.direction == super::items::TO_PHONE && item.fetched_at.is_none())
            .map(|item| ItemV1 {
                id: format!("shared:{}", item.item_id),
                kind: "shared".into(),
                agent: None,
                place: None,
            }),
    );
    items
}

/// What to send now, and what is recorded as told. A look while the phone
/// has an app session open, and each phone's first look, only record what
/// waits.
pub(crate) fn due(state: &AppState, now: i64) -> Vec<OutgoingV1> {
    let targets = storage::companion_push_targets(&state.paths).unwrap_or_default();
    if targets.is_empty() {
        return Vec::new();
    }
    let grants = state
        .companion
        .lock()
        .list(&state.paths, now)
        .unwrap_or_default();
    let attention: Vec<ItemV1> = super::attention::attention(state, now)
        .items
        .into_iter()
        .map(|item| ItemV1 {
            id: item.id,
            kind: item.kind.to_owned(),
            agent: Some(item.agent),
            place: item.place,
        })
        .collect();
    let Ok(master_key) = config::master_key(&state.config.read()) else {
        return Vec::new();
    };
    let host_name = crate::transfer::device_name();
    let host_ref = state.local_host_ref.as_str().to_owned();
    let mut outgoing = Vec::new();
    let mut told = TOLD.lock();
    told.retain(|grant_id, _| targets.iter().any(|target| &target.grant_id == grant_id));
    for target in targets {
        let Some(grant) = grants
            .iter()
            .find(|grant| grant.grant_id == target.grant_id && !grant.lapsed)
        else {
            continue;
        };
        let open = state
            .companion
            .lock()
            .phone_session_open(&grant.phone_host_ref, now);
        let current = items(state, &grant.phone_host_ref, &attention);
        let record = told.entry(target.grant_id.clone()).or_default();
        if open || !record.seeded {
            record.seeded = true;
            record.items = current.iter().map(|item| item.id.clone()).collect();
            continue;
        }
        // An item that left and comes back is new again.
        record
            .items
            .retain(|id| current.iter().any(|item| &item.id == id));
        while record.sent_at.front().is_some_and(|at| now - at >= 60) {
            record.sent_at.pop_front();
        }
        let Some(key) =
            crypto::unwrap_bytes(&target.sealed_key, &target.sealed_key_nonce, &master_key)
                .ok()
                .and_then(|key| String::from_utf8(key).ok())
        else {
            continue;
        };
        let new: Vec<ItemV1> = current
            .into_iter()
            .filter(|item| !record.items.contains(&item.id))
            .collect();
        for item in new {
            if record.sent_at.len() >= NOTICES_PER_MINUTE {
                break;
            }
            let notice = PushNoticeV1 {
                kind: item.kind.clone(),
                agent: item.agent.clone(),
                place: item.place.clone(),
                host_name: host_name.clone(),
                host_ref: host_ref.clone(),
                item_id: item.id.clone(),
                at: now,
            };
            let Ok(sealed_notice) = seal_notice(&key, &notice) else {
                continue;
            };
            record.items.insert(item.id.clone());
            record.sent_at.push_back(now);
            outgoing.push(OutgoingV1 {
                grant_id: target.grant_id.clone(),
                relay_url: target.relay_url.clone(),
                send: RelaySendV1 {
                    send_capability: target.send_capability.clone(),
                    collapse_id: collapse_id(&host_ref, &item.id),
                    sealed_notice,
                },
            });
        }
    }
    outgoing
}

/// Posts one notice to its relay. A relay that says the token is gone ends
/// the target.
pub(crate) async fn send(
    state: &AppState,
    client: &reqwest::Client,
    outgoing: OutgoingV1,
) -> AppResult<RelayAnswerV1> {
    let answer = client
        .post(format!("{}/v1/send", outgoing.relay_url))
        .json(&outgoing.send)
        .send()
        .await
        .map_err(|error| {
            AppError::Network(format!("The push relay could not be reached: {error}"))
        })?;
    let status = answer.status();
    let answer: RelayAnswerV1 = answer.json().await.map_err(|_| {
        AppError::Network(format!(
            "The push relay answered {status} without saying more."
        ))
    })?;
    if answer.gone {
        turn_off(state, &outgoing.grant_id)?;
    }
    Ok(answer)
}

/// Starts the sender for this Host's life.
pub(crate) fn start(state: &Arc<AppState>) {
    let weak = Arc::downgrade(state);
    state.spawn(async move {
        let Ok(client) = reqwest::Client::builder().timeout(SEND_TIMEOUT).build() else {
            return;
        };
        loop {
            tokio::time::sleep(PUSH_TICK).await;
            let Some(state) = weak.upgrade() else { break };
            for outgoing in due(&state, storage::now_ts()) {
                match send(&state, &client, outgoing).await {
                    Ok(answer) if answer.sent => {
                        logging::write_transfer_line("[pastey companion] event=push_sent")
                    }
                    Ok(answer) => logging::write_transfer_line(&format!(
                        "[pastey companion] event=push_not_sent gone={}",
                        answer.gone
                    )),
                    Err(error) => logging::write_error_line(&format!(
                        "[pastey companion] event=push_failed problem={}",
                        error.message()
                    )),
                }
            }
        }
    });
}
