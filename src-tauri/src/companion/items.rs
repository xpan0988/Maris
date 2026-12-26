//! Sharing on the companion link (docs/research/mobile-product-definition.md
//! §6.2, D11): text and files from the phone to this Host, and items this
//! Host's user holds for the phone until it fetches them.
//!
//! - From the phone: `ShareText` lands at once; `ShareFile` announces a file
//!   by name, size and digest (all signed with the request), and its bytes
//!   follow as `Upload` frames on the same link. The file lands in the
//!   Inbox folder, as a received Bridge file does, only once every byte
//!   arrived and matches the signed digest. Text, and a PNG or JPEG image
//!   once it landed, can also go to this computer's clipboard.
//! - For the phone: the desk's "Send to <phone>" holds text or a copy of a
//!   file here. Nothing is pushed: the phone lists (`ListShared`), and
//!   `FetchShared` returns the text, or opens a download whose bytes it
//!   reads with `Download` frames.
//!
//! A transfer id is good only on the link session that opened it, and only
//! while that session's app session is open; nothing is queued on the
//! phone, and an unfinished upload leaves nothing behind.

use std::{
    collections::HashMap,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};

use maris_companion::link::{ChunkAtV1, ChunkV1, TRANSFER_CHUNK_BYTES};

use super::CompanionRefusalV1;
use crate::{
    config, crypto,
    error::{AppError, AppResult},
    host_runtime::HostRuntime as AppState,
    storage::{self, StoredCompanionItem},
};

/// The largest file shared either way on the link.
pub(crate) const MAX_SHARED_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Transfers one link session may have open at once.
const MAX_OPEN_TRANSFERS: usize = 4;
/// A transfer that saw no bytes for this long is dropped.
const TRANSFER_IDLE_SECONDS: i64 = 10 * 60;

pub(crate) const FROM_PHONE: &str = "from_phone";
pub(crate) const TO_PHONE: &str = "to_phone";

struct UploadV1 {
    phone_host_ref: String,
    name: String,
    mime_type: String,
    size: u64,
    blake3: String,
    part: PathBuf,
    file: fs::File,
    hasher: blake3::Hasher,
    received: u64,
    /// Put it on the clipboard once whole, if it is an image.
    copy: bool,
}

struct DownloadV1 {
    item: StoredCompanionItem,
    path: PathBuf,
    size: u64,
}

enum TransferKindV1 {
    Upload(UploadV1),
    Download(DownloadV1),
}

struct TransferV1 {
    session_pair: String,
    touched_at: i64,
    kind: TransferKindV1,
}

impl TransferV1 {
    fn drop_part(self) {
        if let TransferKindV1::Upload(upload) = self.kind {
            drop(upload.file);
            let _ = fs::remove_file(upload.part);
        }
    }
}

static TRANSFERS: LazyLock<Mutex<HashMap<String, TransferV1>>> = LazyLock::new(Default::default);

/// What the phone sees of one item.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SharedItemV1 {
    pub(crate) item_id: String,
    pub(crate) direction: String,
    pub(crate) kind: String,
    pub(crate) name: Option<String>,
    pub(crate) mime_type: Option<String>,
    pub(crate) size: i64,
    pub(crate) blake3: String,
    pub(crate) created_at: i64,
    pub(crate) fetched_at: Option<i64>,
}

impl From<&StoredCompanionItem> for SharedItemV1 {
    fn from(item: &StoredCompanionItem) -> Self {
        Self {
            item_id: item.item_id.clone(),
            direction: item.direction.clone(),
            kind: item.kind.clone(),
            name: item.display_name.clone(),
            mime_type: item.mime_type.clone(),
            size: item.size_bytes,
            blake3: item.blake3.clone(),
            created_at: item.created_at,
            fetched_at: item.fetched_at,
        }
    }
}

/// What the desk shows of one item: the phone's name, and the text or the
/// file's place on this computer.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeskSharedItemV1 {
    #[serde(flatten)]
    pub(crate) item: SharedItemV1,
    pub(crate) phone_host_ref: String,
    pub(crate) phone_name: String,
    pub(crate) text: Option<String>,
    pub(crate) path: Option<String>,
}

fn refused(message: &str) -> CompanionRefusalV1 {
    CompanionRefusalV1::new("companion_command_refused", message)
}

fn transfer_gone() -> CompanionRefusalV1 {
    CompanionRefusalV1::new(
        "companion_transfer_unknown",
        "That transfer is not open on this link. Start it again.",
    )
}

fn master_key(state: &AppState) -> AppResult<[u8; 32]> {
    config::master_key(&state.config.read())
}

fn new_item(
    phone_host_ref: &str,
    direction: &str,
    kind: &str,
    size: u64,
    blake3: String,
) -> StoredCompanionItem {
    StoredCompanionItem {
        item_id: uuid::Uuid::new_v4().to_string(),
        phone_host_ref: phone_host_ref.to_owned(),
        direction: direction.to_owned(),
        kind: kind.to_owned(),
        display_name: None,
        mime_type: None,
        size_bytes: size as i64,
        blake3,
        sealed: None,
        sealed_nonce: None,
        file_path: None,
        created_at: storage::now_ts(),
        fetched_at: None,
    }
}

/// Seals `text` as a new item.
fn text_item(
    state: &AppState,
    phone_host_ref: &str,
    direction: &str,
    text: &str,
) -> AppResult<StoredCompanionItem> {
    let (sealed, nonce) = crypto::wrap_bytes(text.as_bytes(), &master_key(state)?)?;
    let mut item = new_item(
        phone_host_ref,
        direction,
        "text",
        text.len() as u64,
        blake3::hash(text.as_bytes()).to_hex().to_string(),
    );
    item.mime_type = Some("text/plain".to_owned());
    item.sealed = Some(sealed);
    item.sealed_nonce = Some(nonce);
    storage::insert_companion_item(&state.paths, &item)?;
    Ok(item)
}

fn opened_text(state: &AppState, item: &StoredCompanionItem) -> AppResult<String> {
    let (Some(sealed), Some(nonce)) = (&item.sealed, &item.sealed_nonce) else {
        return Err(AppError::InvalidInput(
            "That text is not stored here.".into(),
        ));
    };
    String::from_utf8(crypto::unwrap_bytes(sealed, nonce, &master_key(state)?)?)
        .map_err(|_| AppError::InvalidInput("That text is not stored here.".into()))
}

/// Text from the phone; also on this computer's clipboard when asked.
pub(crate) fn share_text(
    state: &AppState,
    phone_host_ref: &str,
    text: &str,
    copy: bool,
) -> AppResult<Value> {
    let item = text_item(state, phone_host_ref, FROM_PHONE, text)?;
    let copy_problem = copy
        .then(|| {
            state
                .write_clipboard(text)
                .err()
                .map(|error| error.message())
        })
        .flatten();
    Ok(json!({
        "item": SharedItemV1::from(&item),
        "copied": copy && copy_problem.is_none(),
        "copyProblem": copy_problem,
    }))
}

/// Drops transfers that went quiet, and returns how many `session_pair`
/// still has open.
fn sweep(transfers: &mut HashMap<String, TransferV1>, session_pair: &str, now: i64) -> usize {
    let stale: Vec<String> = transfers
        .iter()
        .filter(|(_, transfer)| now - transfer.touched_at > TRANSFER_IDLE_SECONDS)
        .map(|(id, _)| id.clone())
        .collect();
    for id in stale {
        if let Some(transfer) = transfers.remove(&id) {
            transfer.drop_part();
        }
    }
    transfers
        .values()
        .filter(|transfer| transfer.session_pair == session_pair)
        .count()
}

fn open_transfer(session_pair: &str, kind: TransferKindV1) -> AppResult<String> {
    let now = storage::now_ts();
    let mut transfers = TRANSFERS.lock();
    if sweep(&mut transfers, session_pair, now) >= MAX_OPEN_TRANSFERS {
        return Err(AppError::InvalidInput(
            "Too many transfers are open. Finish one first.".into(),
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    transfers.insert(
        id.clone(),
        TransferV1 {
            session_pair: session_pair.to_owned(),
            touched_at: now,
            kind,
        },
    );
    Ok(id)
}

/// Ends every transfer of a link session that closed.
pub(crate) fn link_closed(session_pair: &str) {
    let mut transfers = TRANSFERS.lock();
    let ids: Vec<String> = transfers
        .iter()
        .filter(|(_, transfer)| transfer.session_pair == session_pair)
        .map(|(id, _)| id.clone())
        .collect();
    for id in ids {
        if let Some(transfer) = transfers.remove(&id) {
            transfer.drop_part();
        }
    }
}

/// A file the phone will send: its bytes follow as `Upload` frames.
#[allow(clippy::too_many_arguments)]
pub(crate) fn announce(
    state: &AppState,
    session_pair: &str,
    phone_host_ref: &str,
    name: &str,
    mime_type: &str,
    size: u64,
    blake3: &str,
    copy: bool,
) -> AppResult<Value> {
    if size == 0 || size > MAX_SHARED_FILE_BYTES {
        return Err(AppError::InvalidInput(format!(
            "A file shared with this computer holds 1 byte to {} MB.",
            MAX_SHARED_FILE_BYTES / (1024 * 1024)
        )));
    }
    fs::create_dir_all(&state.paths.temp_dir)?;
    let part = state
        .paths
        .temp_dir
        .join(format!("companion-upload-{}.part", uuid::Uuid::new_v4()));
    let file = fs::File::create(&part)?;
    let upload = UploadV1 {
        phone_host_ref: phone_host_ref.to_owned(),
        name: name.to_owned(),
        mime_type: mime_type.to_owned(),
        size,
        blake3: blake3.to_ascii_lowercase(),
        part: part.clone(),
        file,
        hasher: blake3::Hasher::new(),
        received: 0,
        copy,
    };
    match open_transfer(session_pair, TransferKindV1::Upload(upload)) {
        Ok(transfer_id) => {
            Ok(json!({ "transferId": transfer_id, "chunkBytes": TRANSFER_CHUNK_BYTES }))
        }
        Err(error) => {
            let _ = fs::remove_file(part);
            Err(error)
        }
    }
}

/// The next bytes of an announced file. A chunk the Host already has is
/// acknowledged again and ignored; the whole file is checked against the
/// signed digest before it lands.
pub(crate) fn upload(
    state: &AppState,
    session_pair: &str,
    chunk: &ChunkV1,
) -> Result<Value, CompanionRefusalV1> {
    let now = storage::now_ts();
    if !state.companion.lock().session_open(session_pair, now) {
        return Err(CompanionRefusalV1::no_session());
    }
    let bytes = chunk
        .decoded()
        .ok_or_else(|| refused("That part of the file is malformed."))?;
    let mut transfers = TRANSFERS.lock();
    let Some(transfer) = transfers
        .get_mut(&chunk.transfer_id)
        .filter(|transfer| transfer.session_pair == session_pair)
    else {
        return Err(transfer_gone());
    };
    let TransferKindV1::Upload(upload) = &mut transfer.kind else {
        return Err(transfer_gone());
    };
    transfer.touched_at = now;
    let end = chunk.offset.saturating_add(bytes.len() as u64);
    if end <= upload.received {
        return Ok(json!({ "received": upload.received }));
    }
    if chunk.offset != upload.received || end > upload.size {
        let received = upload.received;
        return Err(refused(&format!(
            "This computer has the first {received} bytes; send from there."
        )));
    }
    let written = upload.file.write_all(&bytes);
    if written.is_err() {
        if let Some(transfer) = transfers.remove(&chunk.transfer_id) {
            transfer.drop_part();
        }
        return Err(refused(
            "This computer could not keep the file. Send it again.",
        ));
    }
    upload.hasher.update(&bytes);
    upload.received = end;
    if end < upload.size {
        return Ok(json!({ "received": end }));
    }
    let Some(TransferV1 {
        kind: TransferKindV1::Upload(upload),
        ..
    }) = transfers.remove(&chunk.transfer_id)
    else {
        return Err(transfer_gone());
    };
    drop(transfers);
    land(state, upload).map_err(|error| refused(&error.message()))
}

/// A whole upload: checked, then moved into the Inbox folder.
fn land(state: &AppState, upload: UploadV1) -> AppResult<Value> {
    let UploadV1 {
        phone_host_ref,
        name,
        mime_type,
        size,
        blake3,
        part,
        file,
        hasher,
        copy,
        ..
    } = upload;
    file.sync_all()?;
    drop(file);
    if hasher.finalize().to_hex().as_str() != blake3 {
        let _ = fs::remove_file(&part);
        return Err(AppError::InvalidInput(
            "The file did not arrive intact. Send it again.".into(),
        ));
    }
    let inbox = config::effective_inbox_dir(&state.paths, &state.config.read());
    let landed = storage::next_inbox_path_excluding(&inbox, Some(&name), &[])?;
    if fs::rename(&part, &landed).is_err() {
        fs::copy(&part, &landed)?;
        let _ = fs::remove_file(&part);
    }
    let mut item = new_item(&phone_host_ref, FROM_PHONE, "file", size, blake3);
    item.display_name = landed
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned);
    item.mime_type = Some(mime_type);
    item.file_path = Some(landed.display().to_string());
    storage::insert_companion_item(&state.paths, &item)?;
    let copy_problem = copy.then(|| copy_image(state, &landed).err()).flatten();
    Ok(json!({
        "item": SharedItemV1::from(&item),
        "received": size,
        "copied": copy && copy_problem.is_none(),
        "copyProblem": copy_problem,
    }))
}

/// Largest image put on the clipboard, each side, in pixels.
const MAX_CLIPBOARD_SIDE: u32 = 16_384;

/// A landed image onto this computer's clipboard, as its pixels. Only PNG
/// and JPEG are read, within bounds; any other file stays in the Inbox only.
fn copy_image(state: &AppState, path: &std::path::Path) -> Result<(), String> {
    let only_inbox = "Only text and PNG or JPEG images go on this computer's clipboard; the file is in the Inbox.";
    let mut reader = image::ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|_| only_inbox.to_owned())?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        return Err(only_inbox.into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_CLIPBOARD_SIDE);
    limits.max_image_height = Some(MAX_CLIPBOARD_SIDE);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|_| {
            "The image could not be read for the clipboard; the file is in the Inbox.".to_owned()
        })?
        .into_rgba8();
    let (width, height) = decoded.dimensions();
    state
        .write_clipboard_image(decoded.into_raw(), width, height)
        .map_err(|error| error.message())
}

/// The version of what this Host has from `phone_host_ref` and holds for it.
fn items_version(items: &[StoredCompanionItem]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"maris-companion-shared-v1\0");
    for item in items {
        hasher.update(item.item_id.as_bytes());
        hasher.update(if item.fetched_at.is_some() {
            b"\x01"
        } else {
            b"\x00"
        });
    }
    format!("shared:{}", hasher.finalize().to_hex())
}

pub(crate) fn shared_version(state: &AppState, phone_host_ref: &str) -> Option<String> {
    storage::list_companion_items(&state.paths, Some(phone_host_ref))
        .ok()
        .map(|items| items_version(&items))
}

/// `ListShared`: this phone's items both ways, newest first.
pub(crate) fn list(state: &AppState, phone_host_ref: &str) -> AppResult<Value> {
    let items = storage::list_companion_items(&state.paths, Some(phone_host_ref))?;
    Ok(json!({
        "items": items.iter().map(SharedItemV1::from).collect::<Vec<_>>(),
        "version": items_version(&items),
    }))
}

fn phone_item(
    state: &AppState,
    phone_host_ref: &str,
    item_id: &str,
) -> AppResult<StoredCompanionItem> {
    storage::companion_item(&state.paths, item_id)?
        .filter(|item| item.phone_host_ref == phone_host_ref)
        .ok_or_else(|| AppError::NotFound("That item is not on this computer any more.".into()))
}

fn fetched(state: &AppState, item: &StoredCompanionItem) -> AppResult<()> {
    if item.direction == TO_PHONE {
        storage::companion_item_fetched(&state.paths, &item.item_id, storage::now_ts())?;
    }
    Ok(())
}

/// `FetchShared`: the text, or a download of the file.
pub(crate) fn fetch(
    state: &AppState,
    session_pair: &str,
    phone_host_ref: &str,
    item_id: &str,
) -> AppResult<Value> {
    let item = phone_item(state, phone_host_ref, item_id)?;
    if item.kind == "text" {
        let text = opened_text(state, &item)?;
        fetched(state, &item)?;
        return Ok(json!({ "item": SharedItemV1::from(&item), "text": text }));
    }
    let path = item
        .file_path
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_default();
    let size = fs::metadata(&path)
        .map(|metadata| metadata.len())
        .ok()
        .filter(|size| *size == item.size_bytes as u64);
    let Some(size) = size else {
        return Err(AppError::NotFound(
            "That file is no longer where this computer kept it.".into(),
        ));
    };
    let view = SharedItemV1::from(&item);
    let transfer_id = open_transfer(
        session_pair,
        TransferKindV1::Download(DownloadV1 { item, path, size }),
    )?;
    Ok(json!({ "item": view, "transferId": transfer_id, "chunkBytes": TRANSFER_CHUNK_BYTES }))
}

/// Bytes of an open download, from `offset`.
pub(crate) fn download(
    state: &AppState,
    session_pair: &str,
    at: &ChunkAtV1,
) -> Result<Value, CompanionRefusalV1> {
    let now = storage::now_ts();
    if !state.companion.lock().session_open(session_pair, now) {
        return Err(CompanionRefusalV1::no_session());
    }
    let mut transfers = TRANSFERS.lock();
    let Some(transfer) = transfers
        .get_mut(&at.transfer_id)
        .filter(|transfer| transfer.session_pair == session_pair)
    else {
        return Err(transfer_gone());
    };
    let TransferKindV1::Download(download) = &transfer.kind else {
        return Err(transfer_gone());
    };
    transfer.touched_at = now;
    if at.offset >= download.size {
        return Err(refused("That is past the end of the file."));
    }
    let length = (download.size - at.offset).min(TRANSFER_CHUNK_BYTES as u64) as usize;
    let mut bytes = vec![0u8; length];
    let read = fs::File::open(&download.path).and_then(|mut file| {
        file.seek(SeekFrom::Start(at.offset))
            .and_then(|_| file.read_exact(&mut bytes))
    });
    if read.is_err() {
        transfers.remove(&at.transfer_id);
        return Err(refused(
            "That file is no longer where this computer kept it.",
        ));
    }
    let done = at.offset + length as u64 == download.size;
    if done {
        if let Some(TransferV1 {
            kind: TransferKindV1::Download(download),
            ..
        }) = transfers.remove(&at.transfer_id)
        {
            drop(transfers);
            fetched(state, &download.item).map_err(CompanionRefusalV1::storage)?;
        }
    }
    Ok(json!({ "offset": at.offset, "bytes": STANDARD.encode(bytes), "done": done }))
}

// The desk.

fn paired_phone_name(state: &AppState, phone_host_ref: &str) -> AppResult<String> {
    storage::list_companion_devices(&state.paths)?
        .into_iter()
        .find(|device| device.phone_host_ref == phone_host_ref)
        .map(|device| device.device_name)
        .ok_or_else(|| AppError::NotFound("That phone is not paired with this computer.".into()))
}

/// "Send to <phone>": text held until the phone fetches it.
pub(crate) fn hold_text(
    state: &AppState,
    phone_host_ref: &str,
    text: &str,
) -> AppResult<DeskSharedItemV1> {
    paired_phone_name(state, phone_host_ref)?;
    if text.trim().is_empty() || text.len() > maris_companion::MAX_TEXT_BYTES {
        return Err(AppError::InvalidInput(
            "Text sent to a phone holds 1 character to 64 KB.".into(),
        ));
    }
    let item = text_item(state, phone_host_ref, TO_PHONE, text)?;
    desk_item(state, item)
}

fn outbox(state: &AppState) -> PathBuf {
    state.paths.app_data_dir.join("companion-outbox")
}

/// "Send to <phone>": a copy of the file, held until the phone fetches it
/// and the user removes it.
pub(crate) fn hold_file(
    state: &AppState,
    phone_host_ref: &str,
    path: &Path,
) -> AppResult<DeskSharedItemV1> {
    paired_phone_name(state, phone_host_ref)?;
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_SHARED_FILE_BYTES {
        return Err(AppError::InvalidInput(format!(
            "A file sent to a phone holds 1 byte to {} MB.",
            MAX_SHARED_FILE_BYTES / (1024 * 1024)
        )));
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file")
        .to_owned();
    let mime_type = mime_guess::from_path(path)
        .first_raw()
        .unwrap_or("application/octet-stream")
        .to_owned();
    let id = uuid::Uuid::new_v4().to_string();
    let folder = outbox(state).join(&id);
    fs::create_dir_all(&folder)?;
    let copy = folder.join(&name);
    let mut hasher = blake3::Hasher::new();
    {
        let mut source = fs::File::open(path)?;
        let mut target = fs::File::create(&copy)?;
        let mut buffer = vec![0u8; 256 * 1024];
        loop {
            let read = source.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            target.write_all(&buffer[..read])?;
        }
        target.sync_all()?;
    }
    let size = fs::metadata(&copy)?.len();
    let mut item = new_item(
        phone_host_ref,
        TO_PHONE,
        "file",
        size,
        hasher.finalize().to_hex().to_string(),
    );
    item.item_id = id;
    item.display_name = Some(name);
    item.mime_type = Some(mime_type);
    item.file_path = Some(copy.display().to_string());
    if let Err(error) = storage::insert_companion_item(&state.paths, &item) {
        let _ = fs::remove_dir_all(&folder);
        return Err(error);
    }
    desk_item(state, item)
}

fn desk_item(state: &AppState, item: StoredCompanionItem) -> AppResult<DeskSharedItemV1> {
    let phone_name = paired_phone_name(state, &item.phone_host_ref)
        .unwrap_or_else(|_| "A phone no longer paired".to_owned());
    let text = if item.kind == "text" {
        opened_text(state, &item).ok()
    } else {
        None
    };
    Ok(DeskSharedItemV1 {
        item: SharedItemV1::from(&item),
        phone_host_ref: item.phone_host_ref.clone(),
        phone_name,
        text,
        path: item.file_path.clone(),
    })
}

/// Every phone's items, newest first, for the desk.
pub(crate) fn desk_items(state: &AppState) -> AppResult<Vec<DeskSharedItemV1>> {
    storage::list_companion_items(&state.paths, None)?
        .into_iter()
        .map(|item| desk_item(state, item))
        .collect()
}

/// Removes an item. A held file's copy goes with it; a received file stays
/// in the Inbox folder, where the user put it to use.
pub(crate) fn remove(state: &AppState, item_id: &str) -> AppResult<bool> {
    let Some(item) = storage::companion_item(&state.paths, item_id)? else {
        return Ok(false);
    };
    remove_held_copy(state, &item);
    storage::delete_companion_item(&state.paths, item_id)
}

fn remove_held_copy(state: &AppState, item: &StoredCompanionItem) {
    if item.direction == TO_PHONE && item.kind == "file" {
        let _ = fs::remove_dir_all(outbox(state).join(&item.item_id));
    }
}

/// A forgotten phone fetches nothing more: what was held for it goes.
pub(crate) fn forget_phone(state: &AppState, phone_host_ref: &str) -> AppResult<()> {
    for item in storage::list_companion_items(&state.paths, Some(phone_host_ref))? {
        if item.direction == TO_PHONE {
            remove_held_copy(state, &item);
            storage::delete_companion_item(&state.paths, &item.item_id)?;
        }
    }
    Ok(())
}
