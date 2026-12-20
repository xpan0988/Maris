//! The app's side of the phone core (`maris-phone`): what the screens call.
//!
//! - **Secrets.** The phone's keys, the relay's send capability and each
//!   Host's notification key are Keychain items on this device only (never
//!   in a backup or iCloud); the notification keys are in the App Group's
//!   access group, which the notification extension reads. Files an earlier
//!   build kept move there when the app starts. The Hosts it paired with
//!   (their names, pinned keys and addresses) stay in the app's data
//!   folder, which iOS encrypts while the phone is locked.
//! - **Companion key.** The Secure Enclave's, behind Face ID, Touch ID or
//!   the passcode: asked once to open the app session with every computer,
//!   and again for each step-up. Where there is no Secure Enclave (the
//!   simulator), a software key in the Keychain stands in, and the phone
//!   still asks for Face ID before it signs when it can.
//! - **Links.** One per Host, dialed when the user unlocks it, with the
//!   Host's events sent on to the screens as `host-event`. In the
//!   background every link closes, so each Host sees the phone away at once
//!   and notifies it; back within five minutes, the Hosts that were unlocked
//!   open again without asking, and later the next unlock asks.
//! - **Push.** Turned on with a relay (§7.5): the relay's send capability
//!   for this phone's token, and one notification key per Host, which the
//!   notification extension reads from the folder they share. Each Host is
//!   told the next time it is unlocked.
//! - **Links into the app.** A tapped notification, or a `maris://` link,
//!   becomes the Host and item to open.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime},
};

use maris_companion::{
    link::LinkEventV1,
    push::{collapse_id, item_link, new_notification_key, PushTargetV1},
    CompanionCommandV1,
};
use maris_phone::{
    dial::{Dialer, RelaysV1},
    link::parse_scan,
    AppSessionV1, CompanionKey, HostLink, PairedHostV1, PhoneErrorV1, PhoneKeysV1, Presence, SoftwareCompanionKey,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, OnceCell};

/// How long an app session lasts at most; it ends sooner when the app stays
/// in the background (`AWAY_LOCK`).
const SESSION_SECONDS: i64 = 60 * 60;

/// Away from the app this long (in the background, or the phone locked),
/// the app sessions end and the next unlock asks for the user again.
const AWAY_LOCK: Duration = Duration::from_secs(5 * 60);

/// Since when the app is in the background, and the Hosts that were
/// unlocked then.
struct Away {
    since: SystemTime,
    unlocked: Vec<String>,
}

/// Push, once turned on: where the relay is, its send capability for this
/// phone, and the Hosts told so far.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushV1 {
    relay_url: String,
    send_capability: String,
    told: Vec<String>,
}

/// The secret the notification extension opens notices with: each Host's
/// notification key, by HostRef (JSON).
const NOTICE_KEYS: &str = "notice-keys";
const PHONE_KEYS: &str = "phone-keys";
const COMPANION_KEY: &str = "companion-key";
const PUSH: &str = "push";

type Native = tauri_plugin_maris_native::Native<tauri::Wry>;

/// Where the phone keeps its secrets: the Keychain on iOS; elsewhere (the
/// app built for a desktop, to work on its screens) files in the app's data
/// folder.
struct Secrets {
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    app: AppHandle,
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    dir: PathBuf,
}

impl Secrets {
    /// Whether the notification extension reads it too.
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    fn shared(name: &str) -> bool {
        name == NOTICE_KEYS
    }

    #[cfg(target_os = "ios")]
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.app.state::<Native>().read_secret(name, Self::shared(name))
    }

    #[cfg(target_os = "ios")]
    fn write(&self, name: &str, value: &[u8]) -> Result<(), String> {
        self.app.state::<Native>().write_secret(name, Self::shared(name), value)
    }

    #[cfg(target_os = "ios")]
    fn delete(&self, name: &str) -> Result<(), String> {
        self.app.state::<Native>().delete_secret(name, Self::shared(name))
    }

    #[cfg(not(target_os = "ios"))]
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(self.dir.join(name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    #[cfg(not(target_os = "ios"))]
    fn write(&self, name: &str, value: &[u8]) -> Result<(), String> {
        std::fs::write(self.dir.join(name), value).map_err(|error| error.to_string())
    }

    #[cfg(not(target_os = "ios"))]
    fn delete(&self, name: &str) -> Result<(), String> {
        match std::fs::remove_file(self.dir.join(name)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        }
    }

    /// A secret an earlier build kept as a file moves into the Keychain, and
    /// the file goes. Kept as it is if the Keychain cannot be used.
    #[cfg(target_os = "ios")]
    fn adopt(&self, name: &str, file: &std::path::Path) {
        let Ok(bytes) = std::fs::read(file) else { return };
        let kept = match self.read(name) {
            Ok(Some(_)) => true,
            Ok(None) => self.write(name, &bytes).is_ok(),
            Err(_) => false,
        };
        if kept {
            let _ = std::fs::remove_file(file);
        }
    }

    /// The secret `name`, or one made and kept now if there is none. A
    /// Keychain that cannot be read makes nothing: new keys would be a new
    /// phone to every Host.
    fn read_or_make<T>(&self, name: &str, read: impl Fn(&[u8]) -> Option<T>, make: impl Fn() -> Option<(T, Vec<u8>)>) -> Result<T, String> {
        match self.read(name)? {
            Some(bytes) => read(&bytes).ok_or_else(|| format!("The stored {name} is unreadable.")),
            None => {
                let (value, bytes) = make().ok_or_else(|| format!("No {name} could be made."))?;
                self.write(name, &bytes)?;
                Ok(value)
            }
        }
    }
}

/// The Companion key: the Secure Enclave's, or where there is none (the
/// simulator) a software key standing in for it.
enum Companion {
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    Enclave { app: AppHandle, public_key: Vec<u8> },
    /// `app`: where the phone can still ask for the user (iOS).
    Software { key: SoftwareCompanionKey, app: Option<AppHandle> },
}

impl Companion {
    fn load(app: &AppHandle, secrets: &Secrets) -> Result<Self, String> {
        #[cfg(target_os = "ios")]
        if let Some(public_key) = app.state::<Native>().companion_key()? {
            // A software key an earlier build made is no longer used.
            let _ = secrets.delete(COMPANION_KEY);
            return Ok(Self::Enclave { app: app.clone(), public_key });
        }
        let key = secrets.read_or_make(
            COMPANION_KEY,
            |bytes| SoftwareCompanionKey::from_pkcs8(bytes).ok(),
            || {
                let key = SoftwareCompanionKey::generate().ok()?;
                let bytes = key.pkcs8().to_vec();
                Some((key, bytes))
            },
        )?;
        Ok(Self::Software { key, app: cfg!(target_os = "ios").then(|| app.clone()) })
    }

    fn is_software(&self) -> bool {
        matches!(self, Self::Software { .. })
    }

    /// Asks for the user now, for what `presence` will sign later in this
    /// app session. Where the phone cannot ask (no iOS), nothing.
    fn ask(&self, presence: Presence) -> maris_phone::Result<()> {
        let app = match self {
            Self::Enclave { app, .. } => app,
            Self::Software { app: Some(app), .. } => app,
            Self::Software { app: None, .. } => return Ok(()),
        };
        waiting(|| app.state::<Native>().confirm_presence(presence.fresh(), presence.reason())).map(|_| ()).map_err(not_signed)
    }
}

/// Runs `work`, which waits on the system's prompt for as long as the user
/// takes, without holding up the async runtime's other tasks.
fn waiting<T>(work: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(_) => tokio::task::block_in_place(work),
        Err(_) => work(),
    }
}

fn not_signed(refusal: tauri_plugin_maris_native::NotSigned) -> PhoneErrorV1 {
    match refusal {
        tauri_plugin_maris_native::NotSigned::Declined(message) => PhoneErrorV1::Presence(message),
        tauri_plugin_maris_native::NotSigned::Failed(message) => PhoneErrorV1::Key(message),
    }
}

impl CompanionKey for Companion {
    fn public_key(&self) -> Vec<u8> {
        match self {
            Self::Enclave { public_key, .. } => public_key.clone(),
            Self::Software { key, .. } => key.public_key(),
        }
    }

    fn sign(&self, message: &[u8], presence: Presence) -> maris_phone::Result<Vec<u8>> {
        match self {
            Self::Enclave { app, .. } => {
                waiting(|| app.state::<Native>().companion_sign(message, presence.fresh(), presence.reason())).map_err(not_signed)
            }
            Self::Software { key, app } => {
                if let Some(app) = app {
                    waiting(|| app.state::<Native>().confirm_presence(presence.fresh(), presence.reason())).map_err(not_signed)?;
                }
                key.sign(message, presence)
            }
        }
    }
}

struct Connected {
    link: Arc<HostLink>,
    session: Option<Arc<AppSessionV1>>,
}

pub struct Phone {
    dir: PathBuf,
    keys: PhoneKeysV1,
    secrets: Secrets,
    /// Made when the app starts, or when it is next needed if it could not
    /// be then (an iPhone with no passcode).
    companion: std::sync::Mutex<Option<Arc<Companion>>>,
    dialer: OnceCell<Dialer>,
    hosts: std::sync::Mutex<Vec<PairedHostV1>>,
    links: Mutex<HashMap<String, Connected>>,
    push: std::sync::Mutex<Option<PushV1>>,
    /// A `maris://` link the system opened the app with, until taken.
    opened: std::sync::Mutex<Option<String>>,
    away: std::sync::Mutex<Option<Away>>,
    /// Hosts opening again after the app came back, until they have.
    resuming: std::sync::Mutex<Vec<String>>,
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

impl Phone {
    pub fn load(app: &AppHandle) -> Result<Self, String> {
        let dir = app.path().app_data_dir().map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let secrets = Secrets { app: app.clone(), dir: dir.clone() };
        #[cfg(target_os = "ios")]
        {
            secrets.adopt(PHONE_KEYS, &dir.join("phone-keys.json"));
            secrets.adopt(COMPANION_KEY, &dir.join("companion-key.pkcs8"));
            secrets.adopt(PUSH, &dir.join("push.json"));
            if let Ok(folder) = app.state::<Native>().shared_folder() {
                secrets.adopt(NOTICE_KEYS, &folder.join("notice-keys.json"));
            }
        }
        let keys = secrets
            .read_or_make(
                PHONE_KEYS,
                |bytes| PhoneKeysV1::from_stored(std::str::from_utf8(bytes).ok()?).ok(),
                || {
                    let keys = PhoneKeysV1::generate().ok()?;
                    let stored = keys.to_stored().into_bytes();
                    Some((keys, stored))
                },
            )
            .map_err(|problem| format!("This phone's keys could not be read or made: {problem}"))?;
        let companion = Companion::load(app, &secrets).ok().map(Arc::new);
        let hosts = std::fs::read(dir.join("hosts.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let push = secrets.read(PUSH).ok().flatten().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Ok(Self {
            dir,
            keys,
            secrets,
            companion: std::sync::Mutex::new(companion),
            dialer: OnceCell::new(),
            hosts: std::sync::Mutex::new(hosts),
            links: Mutex::new(HashMap::new()),
            push: std::sync::Mutex::new(push),
            opened: std::sync::Mutex::new(None),
            away: std::sync::Mutex::new(None),
            resuming: std::sync::Mutex::new(Vec::new()),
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

    /// The Companion key, made now if it could not be before.
    fn companion(&self) -> Answer<Arc<Companion>> {
        let mut held = self.companion.lock().expect("not poisoned");
        if let Some(companion) = held.as_ref() {
            return Ok(companion.clone());
        }
        let made = Arc::new(Companion::load(&self.secrets.app, &self.secrets).map_err(|message| problem("phone_presence", message))?);
        *held = Some(made.clone());
        Ok(made)
    }

    fn save_push(&self, push: Option<&PushV1>) -> Answer<()> {
        let written = match push {
            Some(push) => self.secrets.write(PUSH, &serde_json::to_vec(push).expect("serializes")),
            None => self.secrets.delete(PUSH),
        };
        written.map_err(|message| problem("phone_storage", message))
    }

    /// The notification keys the extension reads, by HostRef.
    fn notice_keys(&self) -> Answer<HashMap<String, String>> {
        let stored = self.secrets.read(NOTICE_KEYS).map_err(|message| problem("phone_storage", message))?;
        Ok(stored.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default())
    }

    fn save_notice_keys(&self, keys: &HashMap<String, String>) -> Answer<()> {
        self.secrets
            .write(NOTICE_KEYS, &serde_json::to_vec(keys).expect("serializes"))
            .map_err(|message| problem("phone_storage", message))
    }

    /// Opens the app session with a Host, dialing it if its link ended, and
    /// tells it about push if it was not told yet.
    async fn open(&self, app: &AppHandle, host_ref: &str) -> Answer {
        let mut links = self.links.lock().await;
        let connected = self.connected(app, &mut links, host_ref).await?;
        let companion = self.companion()?;
        let session = connected.link.open_session(&self.keys, &*companion, SESSION_SECONDS).await?;
        let opened = json!(session.opened());
        connected.session = Some(Arc::new(session));
        drop(links);
        // Not being able to tell it is no reason to refuse the unlock.
        let told = self.tell_host(app, host_ref).await.err().map(|problem| problem.message);
        Ok(json!({ "session": opened, "pushProblem": told }))
    }

    /// The app went to the background: every link closes, so each Host sees
    /// the phone away now rather than when the link times out, and sends
    /// what needs it as notifications.
    pub async fn went_away(&self) {
        let mut links = self.links.lock().await;
        let unlocked: Vec<String> = links
            .iter()
            .filter(|(_, connected)| connected.session.is_some() && !connected.link.is_closed())
            .map(|(host_ref, _)| host_ref.clone())
            .collect();
        for (_, connected) in links.drain() {
            connected.link.close().await;
        }
        drop(links);
        let mut away = self.away.lock().expect("not poisoned");
        if away.is_none() {
            *away = Some(Away { since: SystemTime::now(), unlocked });
        }
    }

    /// Back in front. Away less than `AWAY_LOCK`, the Hosts that were
    /// unlocked open again on the app session's presence, without asking.
    /// Longer (or the clock moved back), the app session ends.
    pub async fn came_back(&self, app: &AppHandle) {
        let Some(away) = self.away.lock().expect("not poisoned").take() else { return };
        if away.since.elapsed().map_or(true, |gone| gone >= AWAY_LOCK) {
            end_presence(app).await;
        } else {
            *self.resuming.lock().expect("not poisoned") = away.unlocked.clone();
            let _ = app.emit("phone-changed", ());
            for host_ref in &away.unlocked {
                // One that cannot is left locked, for the user to unlock.
                let _ = self.open(app, host_ref).await;
                self.resuming.lock().expect("not poisoned").retain(|resumed| resumed != host_ref);
            }
        }
        let _ = app.emit("phone-changed", ());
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
        let companion = self.companion()?;
        let confirm: Option<&dyn CompanionKey> = session.needs_confirmation(&command).then_some(&*companion);
        Ok(link.request(&session, command, state_version, confirm).await?)
    }

    /// Gives an unlocked Host this phone's push target, with a key of its
    /// own, unless it was told already.
    async fn tell_host(&self, app: &AppHandle, host_ref: &str) -> Answer<()> {
        let Some(push) = self.push.lock().expect("not poisoned").clone() else { return Ok(()) };
        if push.told.iter().any(|told| told == host_ref) {
            return Ok(());
        }
        let mut keys = self.notice_keys()?;
        let key = keys.entry(host_ref.to_owned()).or_insert_with(new_notification_key).clone();
        self.save_notice_keys(&keys)?;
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
    /// Opening again after the app came back.
    resuming: bool,
}

#[tauri::command]
pub async fn phone_status(phone: State<'_, Phone>) -> Answer {
    let companion = phone.companion();
    let links = phone.links.lock().await;
    let resuming = phone.resuming.lock().expect("not poisoned").clone();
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
                resuming: resuming.contains(&host.host_ref),
            }
        })
        .collect();
    Ok(json!({
        "hostRef": phone.keys.host_ref(),
        "fingerprint": companion.as_ref().ok().map(|companion| companion.fingerprint()).transpose()?,
        "softwareKey": companion.as_ref().is_ok_and(|companion| companion.is_software()),
        // Why there is no Companion key yet, for the user (no passcode).
        "keyProblem": companion.as_ref().err().map(|problem| problem.message.clone()),
        "hosts": hosts,
        "push": phone.push.lock().expect("not poisoned").as_ref().map(|push| json!({ "relayUrl": push.relay_url, "told": push.told })),
    }))
}

/// Pairs with the computer whose QR code the user scanned (it carries the
/// code) or whose ticket they pasted (with `code` typed from its screen),
/// then asks to become its Companion. The computer's user grants it there,
/// comparing the fingerprint this returns.
#[tauri::command]
pub async fn pair_host(app: AppHandle, phone: State<'_, Phone>, ticket: String, code: String, label: String) -> Answer {
    let (ticket, scanned) = parse_scan(&ticket, &[maris_phone::dial::CARRIER])?;
    let code = scanned.unwrap_or(code);
    if code.trim().is_empty() {
        return Err(problem("phone_pair_code", "Type the code shown on the computer."));
    }
    // The user first: the code is good for one pairing, so a declined Face ID
    // after it would need a new one.
    let companion = phone.companion()?;
    companion.ask(Presence::Enroll)?;
    let dialer = phone.dialer().await?;
    let stream = dialer.open(&ticket.card).await?;
    let label = if label.trim().is_empty() { phone.device_name().to_owned() } else { label.trim().to_owned() };
    let code: String = code.chars().filter(|character| !character.is_whitespace()).collect();
    let (link, paired) = HostLink::pair(stream, &ticket, &code, &phone.keys, &dialer.carrier_key(), &label).await?;
    let enrollment = link.enroll(&phone.keys, &*companion, &label).await?;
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
        "fingerprint": companion.fingerprint()?,
        "enrollment": enrollment,
    }))
}

/// Restore only the paired transport. Opening a session still needs presence.
#[tauri::command]
pub async fn reconnect_host(app: AppHandle, phone: State<'_, Phone>, host_ref: String) -> Answer<()> {
    let host = phone.host(&host_ref)?;
    if phone.links.lock().await.get(&host_ref).is_some_and(|c| !c.link.is_closed()) {
        return Ok(());
    }
    // An offline computer must not block commands to the other Hosts.
    let dialer = phone.dialer().await?;
    let stream = dialer.open(&host.card).await?;
    let link = Arc::new(HostLink::reconnect(stream, &host, &phone.keys, &dialer.carrier_key(), phone.device_name()).await?);
    let mut links = phone.links.lock().await;
    if phone.away.lock().expect("not poisoned").is_some()
        || phone.host(&host_ref)?.device_key != host.device_key
        || links.get(&host_ref).is_some_and(|c| !c.link.is_closed())
    {
        drop(links);
        link.close().await;
        return Ok(());
    }
    Phone::forward_events(&app, &host_ref, &link);
    links.insert(host_ref, Connected { link, session: None });
    Ok(())
}

/// Opens the app session with a Host: on a phone, Face ID.
#[tauri::command]
pub async fn unlock_host(app: AppHandle, phone: State<'_, Phone>, host_ref: String) -> Answer {
    phone.open(&app, &host_ref).await
}

/// Ends the app session's presence: the next unlock asks for the user again.
async fn end_presence(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || app.state::<Native>().end_presence()).await;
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
    let mut links = phone.links.lock().await;
    links.remove(&host_ref);
    let mut hosts = phone.hosts.lock().expect("not poisoned");
    hosts.retain(|host| host.host_ref != host_ref);
    phone.save_hosts(&hosts)
}

/// Reads the QR code a computer shows: its pairing ticket and code.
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
    let _ = phone.secrets.delete(NOTICE_KEYS);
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
    let companion = phone.companion()?;
    let confirm: Option<&dyn CompanionKey> = session.needs_confirmation(&command).then_some(&*companion);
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
