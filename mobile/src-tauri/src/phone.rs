//! The app's side of the phone core (`maris-phone`): what the screens call.
//!
//! - **Keys.** The phone's keys and the Hosts it paired with live in the
//!   app's data folder, which iOS encrypts while the phone is locked.
//!   Moving the keys into the Keychain is still to do.
//! - **Companion key.** A software key stands in for the Secure Enclave key
//!   behind Face ID until that plugin exists (it needs a device): every
//!   signature here would be a Face ID prompt there.
//! - **Links.** One per Host, dialed when the user unlocks it, with the
//!   Host's events sent on to the screens as `host-event`.
//! - **Push.** Turned on with a relay (§7.5): the relay's send capability
//!   for this phone's token, and one notification key per Host, which the
//!   notification extension reads from the folder they share. Each Host is
//!   told the next time it is unlocked.
//! - **Links into the app.** A tapped notification, or a `maris://` link,
//!   becomes the Host and item to open.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use maris_companion::{
    link::LinkEventV1,
    push::{collapse_id, item_link, new_notification_key, PushTargetV1},
    CompanionCommandV1,
};
use maris_phone::{
    dial::{Dialer, RelaysV1},
    link::parse_ticket,
    AppSessionV1, CompanionKey, HostLink, PairedHostV1, PhoneErrorV1, PhoneKeysV1, SoftwareCompanionKey,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, OnceCell};

/// How long an app session lasts at most; the screens end it sooner, when
/// the phone locks or the app stays in the background.
const SESSION_SECONDS: i64 = 60 * 60;

/// Push, once turned on: where the relay is, its send capability for this
/// phone, and the Hosts told so far.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushV1 {
    relay_url: String,
    send_capability: String,
    told: Vec<String>,
}

/// The file the notification extension opens notices with: each Host's
/// notification key, by HostRef.
const NOTICE_KEYS: &str = "notice-keys.json";

type Native = tauri_plugin_maris_native::Native<tauri::Wry>;

struct Connected {
    link: Arc<HostLink>,
    session: Option<Arc<AppSessionV1>>,
}

pub struct Phone {
    dir: PathBuf,
    keys: PhoneKeysV1,
    companion: SoftwareCompanionKey,
    dialer: OnceCell<Dialer>,
    hosts: std::sync::Mutex<Vec<PairedHostV1>>,
    links: Mutex<HashMap<String, Connected>>,
    push: std::sync::Mutex<Option<PushV1>>,
    /// A `maris://` link the system opened the app with, until taken.
    opened: std::sync::Mutex<Option<String>>,
}

/// An error the screens show as it is.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    code: String,
    message: String,
}

impl From<PhoneErrorV1> for Problem {
    fn from(error: PhoneErrorV1) -> Self {
        Self { code: error.code().to_owned(), message: error.to_string() }
    }
}

fn problem(code: &str, message: impl Into<String>) -> Problem {
    Problem { code: code.into(), message: message.into() }
}

type Answer<T = Value> = Result<T, Problem>;

fn read_or_make<T>(path: &PathBuf, read: impl Fn(&[u8]) -> Option<T>, make: impl Fn() -> Option<(T, Vec<u8>)>) -> Option<T> {
    if let Ok(bytes) = std::fs::read(path) {
        return read(&bytes);
    }
    let (value, bytes) = make()?;
    std::fs::write(path, bytes).ok()?;
    Some(value)
}

impl Phone {
    pub fn load(app: &AppHandle) -> Result<Self, String> {
        let dir = app.path().app_data_dir().map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let keys = read_or_make(
            &dir.join("phone-keys.json"),
            |bytes| PhoneKeysV1::from_stored(std::str::from_utf8(bytes).ok()?).ok(),
            || {
                let keys = PhoneKeysV1::generate().ok()?;
                let stored = keys.to_stored().into_bytes();
                Some((keys, stored))
            },
        )
        .ok_or("This phone's keys could not be read or made.")?;
        let companion = read_or_make(
            &dir.join("companion-key.pkcs8"),
            |bytes| SoftwareCompanionKey::from_pkcs8(bytes).ok(),
            || {
                let key = SoftwareCompanionKey::generate().ok()?;
                let bytes = key.pkcs8().to_vec();
                Some((key, bytes))
            },
        )
        .ok_or("The Companion key could not be read or made.")?;
        let hosts = std::fs::read(dir.join("hosts.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let push = std::fs::read(dir.join("push.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Ok(Self {
            dir,
            keys,
            companion,
            dialer: OnceCell::new(),
            hosts: std::sync::Mutex::new(hosts),
            links: Mutex::new(HashMap::new()),
            push: std::sync::Mutex::new(push),
            opened: std::sync::Mutex::new(None),
        })
    }

    /// The system opened the app with a link.
    /// The link the app was last opened with, if the screens have not taken it.
    fn take_opened(&self) -> Option<String> {
        let opened = self.opened.lock().expect("not poisoned").take();
        #[cfg(target_os = "ios")]
        let opened = opened.or_else(|| tauri_plugin_maris_native::launch::take().filter(|url| url.starts_with("maris://")));
        opened
    }

    pub fn opened(&self, url: &str) {
        if url.starts_with("maris://") {
            *self.opened.lock().expect("not poisoned") = Some(url.to_owned());
        }
    }

    fn save_push(&self, push: Option<&PushV1>) -> Answer<()> {
        let path = self.dir.join("push.json");
        let written = match push {
            Some(push) => std::fs::write(&path, serde_json::to_vec(push).expect("serializes")),
            None => std::fs::remove_file(&path).or_else(|error| if error.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(error) }),
        };
        written.map_err(|error| problem("phone_storage", error.to_string()))
    }

    /// The notification keys the extension reads, by HostRef.
    fn notice_keys(app: &AppHandle) -> Answer<(PathBuf, HashMap<String, String>)> {
        let folder = app.state::<Native>().shared_folder().map_err(|message| problem("phone_push", message))?;
        let path = folder.join(NOTICE_KEYS);
        let keys = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Ok((path, keys))
    }

    fn save_notice_keys(path: &PathBuf, keys: &HashMap<String, String>) -> Answer<()> {
        std::fs::write(path, serde_json::to_vec(keys).expect("serializes")).map_err(|error| problem("phone_storage", error.to_string()))
    }

    /// An unlocked Host's link and app session.
    async fn unlocked(&self, app: &AppHandle, host_ref: &str) -> Answer<(Arc<HostLink>, Arc<AppSessionV1>)> {
        let mut links = self.links.lock().await;
        let connected = self.connected(app, &mut links, host_ref).await?;
        let session = connected
            .session
            .clone()
            .ok_or_else(|| problem("companion_session_required", "Unlock this computer first."))?;
        Ok((connected.link.clone(), session))
    }

    /// One command to an unlocked Host.
    async fn call(&self, app: &AppHandle, host_ref: &str, command: CompanionCommandV1, state_version: Option<&str>) -> Answer {
        let (link, session) = self.unlocked(app, host_ref).await?;
        let confirm: Option<&dyn CompanionKey> = session.needs_confirmation(&command).then_some(&self.companion);
        Ok(link.request(&session, command, state_version, confirm).await?)
    }

    /// Gives an unlocked Host this phone's push target, with a key of its
    /// own, unless it was told already.
    async fn tell_host(&self, app: &AppHandle, host_ref: &str) -> Answer<()> {
        let Some(push) = self.push.lock().expect("not poisoned").clone() else { return Ok(()) };
        if push.told.iter().any(|told| told == host_ref) {
            return Ok(());
        }
        let (path, mut keys) = Self::notice_keys(app)?;
        let key = keys.entry(host_ref.to_owned()).or_insert_with(new_notification_key).clone();
        Self::save_notice_keys(&path, &keys)?;
        let target = PushTargetV1 { relay_url: push.relay_url.clone(), send_capability: push.send_capability.clone(), notification_key: key };
        self.call(app, host_ref, CompanionCommandV1::SetPush { push: Some(target) }, None).await?;
        let mut current = self.push.lock().expect("not poisoned");
        if let Some(current) = current.as_mut() {
            if current.relay_url == push.relay_url && !current.told.iter().any(|told| told == host_ref) {
                current.told.push(host_ref.to_owned());
                self.save_push(Some(current))?;
            }
        }
        Ok(())
    }

    async fn dialer(&self) -> Answer<&Dialer> {
        self.dialer
            .get_or_try_init(|| Dialer::start(&self.keys, RelaysV1::Public))
            .await
            .map_err(Problem::from)
    }

    fn save_hosts(&self, hosts: &[PairedHostV1]) -> Answer<()> {
        let bytes = serde_json::to_vec(hosts).map_err(|error| problem("phone_storage", error.to_string()))?;
        std::fs::write(self.dir.join("hosts.json"), bytes).map_err(|error| problem("phone_storage", error.to_string()))
    }

    fn host(&self, host_ref: &str) -> Answer<PairedHostV1> {
        self.hosts
            .lock()
            .expect("not poisoned")
            .iter()
            .find(|host| host.host_ref == host_ref)
            .cloned()
            .ok_or_else(|| problem("phone_unknown_host", "This phone is not paired with that computer."))
    }

    fn device_name(&self) -> &'static str {
        "iPhone"
    }

    /// Sends what a link's Host says changed on to the screens, until the
    /// link ends.
    fn forward_events(app: &AppHandle, host_ref: &str, link: &Arc<HostLink>) {
        let (app, host_ref, link) = (app.clone(), host_ref.to_owned(), link.clone());
        tauri::async_runtime::spawn(async move {
            while let Some(event) = link.next_event().await {
                let (kind, version) = match event {
                    LinkEventV1::AttentionChanged { version } => ("attention", version),
                    LinkEventV1::SharedChanged { version } => ("shared", version),
                };
                let _ = app.emit("host-event", json!({ "hostRef": host_ref, "kind": kind, "version": version }));
            }
            let _ = app.emit("host-event", json!({ "hostRef": host_ref, "kind": "closed" }));
        });
    }

    /// The link to a Host, dialed again if it ended.
    async fn connected<'a>(
        &self,
        app: &AppHandle,
        links: &'a mut HashMap<String, Connected>,
        host_ref: &str,
    ) -> Answer<&'a mut Connected> {
        if links.get(host_ref).is_some_and(|connected| connected.link.is_closed()) {
            links.remove(host_ref);
        }
        if !links.contains_key(host_ref) {
            let host = self.host(host_ref)?;
            let dialer = self.dialer().await?;
            let stream = dialer.open(&host.card).await?;
            let link = Arc::new(HostLink::reconnect(stream, &host, &self.keys, &dialer.carrier_key(), self.device_name()).await?);
            Self::forward_events(app, host_ref, &link);
            links.insert(host_ref.to_owned(), Connected { link, session: None });
        }
        Ok(links.get_mut(host_ref).expect("just inserted"))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostSummary {
    host_ref: String,
    name: String,
    connected: bool,
    unlocked: bool,
}

#[tauri::command]
pub async fn phone_status(phone: State<'_, Phone>) -> Answer {
    let links = phone.links.lock().await;
    let hosts: Vec<HostSummary> = phone
        .hosts
        .lock()
        .expect("not poisoned")
        .iter()
        .map(|host| {
            let connected = links.get(&host.host_ref).filter(|connected| !connected.link.is_closed());
            HostSummary {
                host_ref: host.host_ref.clone(),
                name: host.device_name.clone(),
                connected: connected.is_some(),
                unlocked: connected.is_some_and(|connected| connected.session.is_some()),
            }
        })
        .collect();
    Ok(json!({
        "hostRef": phone.keys.host_ref(),
        "fingerprint": phone.companion.fingerprint()?,
        "softwareKey": true,
        "hosts": hosts,
        "push": phone.push.lock().expect("not poisoned").as_ref().map(|push| json!({ "relayUrl": push.relay_url, "told": push.told })),
    }))
}

/// Pairs with the computer whose ticket the user scanned or pasted, with
/// the code it shows, then asks to become its Companion. The computer's
/// user grants it there, comparing the fingerprint this returns.
#[tauri::command]
pub async fn pair_host(app: AppHandle, phone: State<'_, Phone>, ticket: String, code: String, label: String) -> Answer {
    let ticket = parse_ticket(ticket.trim(), &[maris_phone::dial::CARRIER])?;
    let dialer = phone.dialer().await?;
    let stream = dialer.open(&ticket.card).await?;
    let label = if label.trim().is_empty() { phone.device_name().to_owned() } else { label.trim().to_owned() };
    let code: String = code.chars().filter(|character| !character.is_whitespace()).collect();
    let (link, paired) = HostLink::pair(stream, &ticket, &code, &phone.keys, &dialer.carrier_key(), &label).await?;
    let enrollment = link.enroll(&phone.keys, &phone.companion, &label).await?;
    {
        let mut hosts = phone.hosts.lock().expect("not poisoned");
        hosts.retain(|host| host.host_ref != paired.host_ref);
        hosts.push(paired.clone());
        phone.save_hosts(&hosts)?;
    }
    // A new grant there has no push target yet: tell it at the next unlock.
    // Otherwise a Host is told once, so a target its desk turned off stays off.
    {
        let mut push = phone.push.lock().expect("not poisoned");
        if let Some(push) = push.as_mut() {
            if push.told.iter().any(|told| told == &paired.host_ref) {
                push.told.retain(|told| told != &paired.host_ref);
                phone.save_push(Some(push))?;
            }
        }
    }
    let link = Arc::new(link);
    Phone::forward_events(&app, &paired.host_ref, &link);
    phone.links.lock().await.insert(paired.host_ref.clone(), Connected { link, session: None });
    Ok(json!({
        "hostRef": paired.host_ref,
        "name": paired.device_name,
        "fingerprint": phone.companion.fingerprint()?,
        "enrollment": enrollment,
    }))
}

/// Opens the app session with a Host: on a phone, Face ID.
#[tauri::command]
pub async fn unlock_host(app: AppHandle, phone: State<'_, Phone>, host_ref: String) -> Answer {
    let mut links = phone.links.lock().await;
    let connected = phone.connected(&app, &mut links, &host_ref).await?;
    let session = connected.link.open_session(&phone.keys, &phone.companion, SESSION_SECONDS).await?;
    let opened = json!(session.opened());
    connected.session = Some(Arc::new(session));
    drop(links);
    // Push turned on since this Host was last unlocked: tell it now. Not
    // being able to is no reason to refuse the unlock.
    let told = phone.tell_host(&app, &host_ref).await.err().map(|problem| problem.message);
    Ok(json!({ "session": opened, "pushProblem": told }))
}

/// Ends every app session: the phone locked, or the app stayed in the
/// background.
#[tauri::command]
pub async fn lock_hosts(phone: State<'_, Phone>) -> Answer<()> {
    for connected in phone.links.lock().await.values_mut() {
        connected.session = None;
    }
    Ok(())
}

/// One command to a Host, as JSON (`CompanionCommandV1`). Where the Host's
/// policy asks, the Companion key confirms it: on a phone, Face ID.
#[tauri::command]
pub async fn host_call(
    app: AppHandle,
    phone: State<'_, Phone>,
    host_ref: String,
    command: Value,
    state_version: Option<String>,
) -> Answer {
    let command: CompanionCommandV1 =
        serde_json::from_value(command).map_err(|error| problem("phone_bad_command", error.to_string()))?;
    phone.call(&app, &host_ref, command, state_version.as_deref()).await
}

/// Forgets a computer on this phone. It stays paired there until its user
/// forgets the phone too.
#[tauri::command]
pub async fn forget_host(phone: State<'_, Phone>, host_ref: String) -> Answer<()> {
    phone.links.lock().await.remove(&host_ref);
    let mut hosts = phone.hosts.lock().expect("not poisoned");
    hosts.retain(|host| host.host_ref != host_ref);
    phone.save_hosts(&hosts)
}

/// Reads the QR code a computer shows: its pairing ticket.
#[tauri::command]
pub async fn scan_code(app: AppHandle) -> Answer<String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<tauri_plugin_maris_native::Native<tauri::Wry>>().scan_code()
    })
    .await
    .map_err(|error| problem("phone_scan", error.to_string()))?
    .map_err(|message| problem("phone_scan", message))
}

/// Turns notifications on through a relay: the user allows them, the relay
/// seals this phone's token, and each unlocked Host is told now, the others
/// when next unlocked.
#[tauri::command]
pub async fn turn_on_push(app: AppHandle, phone: State<'_, Phone>, relay_url: String) -> Answer {
    let relay_url = relay_url.trim().trim_end_matches('/').to_owned();
    if !maris_companion::push::relay_url_ok(&relay_url) {
        return Err(problem("phone_push", "A relay is an https:// address (or http:// on this phone)."));
    }
    let native = app.clone();
    let relay = relay_url.clone();
    let send_capability = tauri::async_runtime::spawn_blocking(move || native.state::<Native>().register_push(&relay))
        .await
        .map_err(|error| problem("phone_push", error.to_string()))?
        .map_err(|message| problem("phone_push", message))?;
    let push = PushV1 { relay_url, send_capability, told: Vec::new() };
    phone.save_push(Some(&push))?;
    *phone.push.lock().expect("not poisoned") = Some(push);
    let unlocked: Vec<String> = phone
        .links
        .lock()
        .await
        .iter()
        .filter(|(_, connected)| connected.session.is_some() && !connected.link.is_closed())
        .map(|(host_ref, _)| host_ref.clone())
        .collect();
    let mut problems = Vec::new();
    for host_ref in unlocked {
        if let Err(found) = phone.tell_host(&app, &host_ref).await {
            problems.push(json!({ "hostRef": host_ref, "message": found.message }));
        }
    }
    Ok(json!({ "problems": problems }))
}

/// Turns notifications off: unlocked Hosts are told to stop, the others stop
/// when their sends find the token gone or the phone tells them later.
#[tauri::command]
pub async fn turn_off_push(app: AppHandle, phone: State<'_, Phone>) -> Answer<()> {
    let told = phone.push.lock().expect("not poisoned").take().map(|push| push.told).unwrap_or_default();
    phone.save_push(None)?;
    for host_ref in told {
        let _ = phone.call(&app, &host_ref, CompanionCommandV1::SetPush { push: None }, None).await;
    }
    if let Ok((path, _)) = Phone::notice_keys(&app) {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

/// Where a tapped notification or an opened `maris://` link points, once:
/// the Host and the item's collapse id.
#[tauri::command]
pub async fn take_link(app: AppHandle, phone: State<'_, Phone>) -> Answer {
    let native = app.clone();
    let tapped = tauri::async_runtime::spawn_blocking(move || native.state::<Native>().take_tapped())
        .await
        .map_err(|error| problem("phone_link", error.to_string()))?;
    let link = match tapped {
        Some((host_ref, item_id)) => Some(item_link(&host_ref, &item_id)),
        None => phone.take_opened(),
    };
    Ok(match link.as_deref().and_then(parse_link) {
        Some((host_ref, collapse)) => json!({ "hostRef": host_ref, "collapseId": collapse }),
        None => Value::Null,
    })
}

/// `maris://host/<HostRef>/item/<collapse id>`.
fn parse_link(link: &str) -> Option<(String, String)> {
    let rest = link.strip_prefix("maris://host/")?;
    let (host_ref, collapse) = rest.split_once("/item/")?;
    (!host_ref.is_empty() && collapse.len() == 32 && collapse.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| (host_ref.to_owned(), collapse.to_owned()))
}

/// The attention or shared item of a Host a link names by collapse id, as
/// the Host lists it now; none when it is gone.
#[tauri::command]
pub async fn find_item(app: AppHandle, phone: State<'_, Phone>, host_ref: String, collapse_id: String) -> Answer {
    let wanted = collapse_id;
    let matches = |id: &str| self::collapse_id(&host_ref, id) == wanted;
    let attention = phone.call(&app, &host_ref, CompanionCommandV1::Attention, None).await?;
    if let Some(item) = attention["items"].as_array().into_iter().flatten().find(|item| item["id"].as_str().is_some_and(matches)) {
        return Ok(json!({ "kind": "attention", "item": item }));
    }
    let shared = phone.call(&app, &host_ref, CompanionCommandV1::ListShared, None).await?;
    if let Some(item) = shared["items"].as_array().into_iter().flatten().find(|item| item["itemId"].as_str().is_some_and(matches)) {
        return Ok(json!({ "kind": "shared", "item": item }));
    }
    Ok(Value::Null)
}

/// Largest file the phone sends or keeps from a computer here: the Host's
/// own bound.
const MAX_FILE_BYTES: usize = 256 * 1024 * 1024;

/// A file or photo for an unlocked computer: its bytes are the request's
/// body; `x-maris-host` names the computer and `x-maris-file` carries
/// `{name, mimeType, copy}` as percent-encoded JSON. It lands in that
/// computer's Inbox only whole; with `copy`, an image also goes on its
/// clipboard.
#[tauri::command]
pub async fn send_file(app: AppHandle, phone: State<'_, Phone>, request: tauri::ipc::Request<'_>) -> Answer {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct FileV1 {
        name: String,
        mime_type: String,
        copy: bool,
    }
    let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(percent_decoded);
    let host_ref = header("x-maris-host").ok_or_else(|| problem("phone_bad_command", "No computer named."))?;
    let file: FileV1 = header("x-maris-file")
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(|| problem("phone_bad_command", "The file is not described."))?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(problem("phone_bad_command", "The file's bytes are missing."));
    };
    if bytes.is_empty() || bytes.len() > MAX_FILE_BYTES {
        return Err(problem("phone_file_size", "A file for a computer holds 1 byte to 256 MB."));
    }
    let (link, session) = phone.unlocked(&app, &host_ref).await?;
    // Whether it asks for Face ID depends on the command's class only;
    // `share_file` signs the real one, with the digest.
    let command = CompanionCommandV1::ShareFile {
        name: file.name.clone(),
        mime_type: file.mime_type.clone(),
        size: bytes.len() as u64,
        blake3: String::new(),
        copy_to_clipboard: file.copy,
    };
    let confirm: Option<&dyn CompanionKey> = session.needs_confirmation(&command).then_some(&phone.companion);
    Ok(link.share_file(&session, confirm, &file.name, &file.mime_type, bytes, file.copy).await?)
}

/// Something the computer holds for this phone: text as it is; a file
/// checked and kept in the app's Documents folder, which Files shows under
/// Maris, with a picture of it when it is a small image.
#[tauri::command]
pub async fn fetch_shared_item(app: AppHandle, phone: State<'_, Phone>, host_ref: String, item_id: String) -> Answer {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use maris_phone::session::FetchedContentV1;
    let (link, session) = phone.unlocked(&app, &host_ref).await?;
    let fetched = link.fetch_shared(&session, &item_id).await?;
    let bytes = match fetched.content {
        FetchedContentV1::Text(text) => return Ok(json!({ "item": fetched.item, "text": text })),
        FetchedContentV1::File(bytes) => bytes,
    };
    let folder = app.path().document_dir().map_err(|error| problem("phone_storage", error.to_string()))?;
    std::fs::create_dir_all(&folder).map_err(|error| problem("phone_storage", error.to_string()))?;
    let name = fetched.item["name"].as_str().map(safe_name).unwrap_or_else(|| "From the computer".into());
    let path = unused_path(&folder, &name);
    std::fs::write(&path, &bytes).map_err(|error| problem("phone_storage", error.to_string()))?;
    let mime = fetched.item["mimeType"].as_str().unwrap_or("application/octet-stream").to_owned();
    let picture = (mime.starts_with("image/") && bytes.len() <= 8 * 1024 * 1024).then(|| format!("data:{mime};base64,{}", STANDARD.encode(&bytes)));
    let saved = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
    Ok(json!({ "item": fetched.item, "savedAs": saved, "picture": picture }))
}

/// A file name for this phone's folder: no folders, nothing hidden.
fn safe_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c }).collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_owned();
    if cleaned.is_empty() { "From the computer".into() } else { cleaned.chars().take(120).collect() }
}

/// `name` in `folder`, or `name (2)` and so on if that is taken.
fn unused_path(folder: &std::path::Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    if !path.exists() {
        return path;
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_owned(), format!(".{extension}")),
        _ => (name.to_owned(), String::new()),
    };
    (2..).map(|n| folder.join(format!("{stem} ({n}){extension}"))).find(|path| !path.exists()).expect("some name is free")
}

/// `%XX` sequences decoded, as `encodeURIComponent` made them.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|byte| (*byte as char).to_digit(16));
        match (bytes[index], hex(index + 1), hex(index + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                index += 3;
            }
            (byte, ..) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
