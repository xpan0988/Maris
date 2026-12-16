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

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use maris_companion::{link::LinkEventV1, CompanionCommandV1};
use maris_phone::{
    dial::{Dialer, RelaysV1},
    link::parse_ticket,
    AppSessionV1, CompanionKey, HostLink, PairedHostV1, PhoneErrorV1, PhoneKeysV1, SoftwareCompanionKey,
};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, OnceCell};

/// How long an app session lasts at most; the screens end it sooner, when
/// the phone locks or the app stays in the background.
const SESSION_SECONDS: i64 = 60 * 60;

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
        Ok(Self {
            dir,
            keys,
            companion,
            dialer: OnceCell::new(),
            hosts: std::sync::Mutex::new(hosts),
            links: Mutex::new(HashMap::new()),
        })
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
    Ok(opened)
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
    let (link, session) = {
        let mut links = phone.links.lock().await;
        let connected = phone.connected(&app, &mut links, &host_ref).await?;
        let session = connected
            .session
            .clone()
            .ok_or_else(|| problem("companion_session_required", "Unlock this computer first."))?;
        (connected.link.clone(), session)
    };
    let confirm: Option<&dyn CompanionKey> = session.needs_confirmation(&command).then_some(&phone.companion);
    Ok(link.request(&session, command, state_version.as_deref(), confirm).await?)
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
