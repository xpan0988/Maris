//! The phone's own core (`maris-phone`, what the iOS and Android apps run)
//! against this Host's production link handler: once on the in-memory
//! carrier, once on the production iroh carrier between two endpoints on
//! this machine.

use maris_companion::link::LinkEventV1;
use maris_companion::{CompanionCommandV1, StepUpPolicyV1};
use maris_phone::{
    dial::{Dialer, RelaysV1},
    link::{parse_scan, parse_ticket, LinkStreamV1},
    session::FetchedContentV1,
    CompanionKey, HostLink, PhoneKeysV1, SoftwareCompanionKey,
};

use super::*;
use crate::companion::items;
use crate::connectivity::{iroh_carrier::IrohCarrier, memory_carrier};

const CORE_KEY: &str = "phone-core-carrier-key";

async fn memory_stream(carrier: &Arc<dyn Carrier>, card: &CarrierCardV1) -> LinkStreamV1 {
    let link = carrier.connect(card).await.unwrap();
    let stream = link.open_stream().await.unwrap();
    LinkStreamV1 {
        reader: stream.reader,
        writer: stream.writer,
    }
}

/// The desk's user grants the waiting enrollment, as the consent dialog
/// does, checking the fingerprint the phone shows.
fn grant(
    host: &AppState,
    enrollment: &serde_json::Value,
    companion: &dyn CompanionKey,
    policy: Option<StepUpPolicyV1>,
) -> String {
    host.companion
        .lock()
        .grant(
            &host.paths,
            &GrantCompanionV1 {
                enrollment_id: enrollment["enrollmentId"].as_str().unwrap().to_owned(),
                expected_fingerprint: companion.fingerprint().unwrap(),
                step_up_policy: policy,
                lapse_days: None,
                understood: true,
            },
            storage::now_ts(),
        )
        .unwrap()
        .grant_id
}

/// Everything the app does with a Host, through the phone's core: pair
/// with the code, enroll, open the app session with the Companion key,
/// read, share both ways, confirm what the Host's policy asks to confirm,
/// hear what changed, and come back on the pinned key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_phone_core_pairs_enrolls_and_works_with_a_real_host() {
    let setup = setup();
    let host = &setup.host;
    let keys = PhoneKeysV1::generate().unwrap();
    let companion = SoftwareCompanionKey::generate().unwrap();
    let carrier = setup.network.carrier(CORE_KEY, Arc::new(NoInbound));

    // From what the desk's QR code carries: the ticket and the code.
    let pairing = open_companion_pairing(host).unwrap();
    let scanned = maris_link::wire::encode_scan(&pairing.ticket, &pairing.code);
    let (ticket, code) = parse_scan(&scanned, &[memory_carrier::CARRIER]).unwrap();
    assert_eq!(code.as_deref(), Some(pairing.code.as_str()));
    let stream = memory_stream(&carrier, &ticket.card).await;
    let (link, paired) = HostLink::pair(
        stream,
        &ticket,
        &code.unwrap(),
        &keys,
        CORE_KEY,
        "Core iPhone",
    )
    .await
    .unwrap();
    assert_eq!(paired.host_ref, host.local_host_ref.as_str());
    assert_eq!(paired.card, ticket.card);
    let phone = storage::list_companion_devices(&host.paths).unwrap()[0]
        .phone_host_ref
        .clone();
    assert_eq!(
        phone,
        keys.host_ref(),
        "the Host names the phone by the HostRef its keys derive"
    );

    // Paired is not granted.
    let refused = link
        .open_session(&keys, &companion, 600)
        .await
        .err()
        .unwrap();
    assert_eq!(refused.code(), "companion_grant_inactive");
    let enrollment = link.enroll(&keys, &companion, "Core iPhone").await.unwrap();
    let policy = StepUpPolicyV1 {
        act: true,
        ..StepUpPolicyV1::default()
    };
    let grant_id = grant(host, &enrollment, &companion, Some(policy));

    let session = link.open_session(&keys, &companion, 600).await.unwrap();
    assert_eq!(session.opened().grant_id, grant_id);
    assert_eq!(session.opened().step_up_policy, policy);
    let configuration = link
        .request(&session, CompanionCommandV1::HostConfiguration, None, None)
        .await
        .unwrap();
    assert!(configuration.is_object(), "{configuration}");

    // What the policy asks to confirm is confirmed with the Companion key
    // over the Host's nonce; the Host checks it, then the command's own
    // state (no such task).
    let stop = || CompanionCommandV1::Stop {
        task_id: "no-such-task".into(),
    };
    assert!(session.needs_confirmation(&stop()));
    let unconfirmed = link
        .request(&session, stop(), None, None)
        .await
        .err()
        .unwrap();
    assert_eq!(unconfirmed.code(), "companion_step_up_required");
    let confirmed = link
        .request(&session, stop(), None, Some(&companion))
        .await
        .err()
        .unwrap();
    assert_eq!(confirmed.code(), "companion_command_refused", "{confirmed}");
    let stranger = SoftwareCompanionKey::generate().unwrap();
    let forged = link
        .request(&session, stop(), None, Some(&stranger))
        .await
        .err()
        .unwrap();
    assert_eq!(forged.code(), "companion_step_up_invalid", "{forged}");

    // Sharing: text and a file from the phone, then what the desk holds.
    let shared = CompanionCommandV1::ShareText {
        text: "From the core".into(),
        copy_to_clipboard: false,
    };
    link.request(&session, shared, None, None).await.unwrap();
    let bytes: Vec<u8> = (0..200_003u32)
        .map(|index| (index * 13 % 251) as u8)
        .collect();
    let landed = link
        .share_file(&session, None, "Scan.pdf", "application/pdf", &bytes, false)
        .await
        .unwrap();
    assert_eq!(landed["received"], bytes.len());
    let file = items::desk_items(host)
        .unwrap()
        .into_iter()
        .find(|item| item.item.kind == "file")
        .unwrap();
    assert_eq!(std::fs::read(file.path.unwrap()).unwrap(), bytes);

    let picked = setup._root.join("Notes.bin");
    std::fs::write(&picked, &bytes[..150_000]).unwrap();
    let text = items::hold_text(host, &phone, "From the desk").unwrap();
    let held = items::hold_file(host, &phone, &picked).unwrap();
    let listed = link
        .request(&session, CompanionCommandV1::ListShared, None, None)
        .await
        .unwrap();
    let version = listed["version"].as_str().unwrap().to_owned();
    // Earlier events said "read again" for what the phone itself sent; it
    // is told of this one too.
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            match link.next_event().await {
                Some(LinkEventV1::SharedChanged { version: told }) if told == version => break,
                Some(_) => continue,
                None => panic!("the link ended"),
            }
        }
    })
    .await
    .unwrap();
    let fetched = link
        .fetch_shared(&session, &text.item.item_id)
        .await
        .unwrap();
    assert_eq!(
        fetched.content,
        FetchedContentV1::Text("From the desk".into())
    );
    let fetched = link
        .fetch_shared(&session, &held.item.item_id)
        .await
        .unwrap();
    assert_eq!(
        fetched.content,
        FetchedContentV1::File(bytes[..150_000].to_vec())
    );

    // Back on the pinned key: a new link, a new app session.
    link.close().await;
    let stream = memory_stream(&carrier, &paired.card).await;
    let again = HostLink::reconnect(stream, &paired, &keys, CORE_KEY, "Core iPhone")
        .await
        .unwrap();
    assert_ne!(again.linked().session_pair, "", "a new link session");
    let session = again.open_session(&keys, &companion, 600).await.unwrap();
    again
        .request(&session, CompanionCommandV1::HostConfiguration, None, None)
        .await
        .unwrap();

    // Another phone's keys do not come back as this one.
    let other = PhoneKeysV1::generate().unwrap();
    let stream = memory_stream(&carrier, &paired.card).await;
    assert!(
        HostLink::reconnect(stream, &paired, &other, CORE_KEY, "Core iPhone")
            .await
            .is_err()
    );
}

/// The same, on the production carrier: the phone's iroh dialer reaches
/// this Host's iroh endpoint (direct, on this machine), pairs, opens an app
/// session and comes back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_phone_core_reaches_a_host_over_iroh() {
    let root = temp_root();
    let host = bare_host(&root, "host");
    let iroh = IrohCarrier::start_local(connectivity::inbound_sink(&host))
        .await
        .unwrap();
    let card = CarrierCardV1 {
        direct_addrs: iroh.bound_addrs(),
        relay_url: None,
        ..iroh.local_card()
    };
    let serving = iroh.clone();
    connectivity::use_carrier(&host, move |_| serving as Arc<dyn Carrier>);

    let keys = PhoneKeysV1::generate().unwrap();
    let companion = SoftwareCompanionKey::generate().unwrap();
    let dialer = Dialer::start(&keys, RelaysV1::None).await.unwrap();
    let pairing = open_companion_pairing(&host).unwrap();
    let mut ticket = parse_ticket(&pairing.ticket, &["iroh"]).unwrap();
    ticket.card = card;
    let stream = dialer.open(&ticket.card).await.unwrap();
    let (link, paired) = HostLink::pair(
        stream,
        &ticket,
        &pairing.code,
        &keys,
        &dialer.carrier_key(),
        "Core iPhone",
    )
    .await
    .unwrap();
    let enrollment = link.enroll(&keys, &companion, "Core iPhone").await.unwrap();
    grant(&host, &enrollment, &companion, None);
    let session = link.open_session(&keys, &companion, 600).await.unwrap();
    link.request(&session, CompanionCommandV1::HostConfiguration, None, None)
        .await
        .unwrap();
    link.close().await;

    let stream = dialer.open(&paired.card).await.unwrap();
    let again = HostLink::reconnect(stream, &paired, &keys, &dialer.carrier_key(), "Core iPhone")
        .await
        .unwrap();
    let session = again.open_session(&keys, &companion, 600).await.unwrap();
    again
        .request(&session, CompanionCommandV1::ListShared, None, None)
        .await
        .unwrap();
    dialer.close().await;
}

/// Not a test: a Host for the app in the iOS simulator to pair with, on
/// this machine's loopback. It writes the ticket and code to
/// `$MARIS_SIM_HOST/pairing.txt` and what a QR code carries to `scan.txt`,
/// grants the first phone that enrolls (as
/// the desk's user would, after comparing the fingerprint it prints),
/// holds a text for it, and prints what the phone sends, for as long as
/// `MARIS_SIM_MINUTES` (default 10).
///
/// MARIS_SIM_HOST=$TMPDIR/sim-host cargo test --bin pastey -- --ignored --nocapture a_host_for_the_simulator
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn a_host_for_the_simulator() {
    let out = std::path::PathBuf::from(std::env::var("MARIS_SIM_HOST").expect("MARIS_SIM_HOST"));
    let minutes: u64 = std::env::var("MARIS_SIM_MINUTES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10);
    std::fs::create_dir_all(&out).unwrap();
    let root = temp_root();
    let host = bare_host(&root, "host");
    let iroh = IrohCarrier::start_local(connectivity::inbound_sink(&host))
        .await
        .unwrap();
    let card = CarrierCardV1 {
        direct_addrs: iroh.bound_addrs(),
        relay_url: None,
        ..iroh.local_card()
    };
    let serving = iroh.clone();
    connectivity::use_carrier(&host, move |_| serving as Arc<dyn Carrier>);
    let pairing = open_companion_pairing(&host).unwrap();
    let mut ticket = parse_ticket(&pairing.ticket, &["iroh"]).unwrap();
    ticket.card = card;
    let text = maris_link::wire::encode_ticket(&ticket).unwrap();
    std::fs::write(
        out.join("pairing.txt"),
        format!("{text}\n{}\n", pairing.code),
    )
    .unwrap();
    std::fs::write(
        out.join("scan.txt"),
        maris_link::wire::encode_scan(&text, &pairing.code),
    )
    .unwrap();
    println!("ticket: {text}\ncode: {}", pairing.code);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60);
    let mut granted: Option<String> = None;
    let mut seen = 0;
    while std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if granted.is_none() {
            let waiting = host.companion.lock().pending_enrollments(storage::now_ts());
            if let Some(waiting) = waiting.first() {
                println!(
                    "granting {} ({}), fingerprint {}",
                    waiting.label, waiting.phone_host_ref, waiting.fingerprint
                );
                host.companion
                    .lock()
                    .grant(
                        &host.paths,
                        &GrantCompanionV1 {
                            enrollment_id: waiting.enrollment_id.clone(),
                            expected_fingerprint: waiting.fingerprint.clone(),
                            step_up_policy: None,
                            lapse_days: None,
                            understood: true,
                        },
                        storage::now_ts(),
                    )
                    .unwrap();
                items::hold_text(&host, &waiting.phone_host_ref, "Hello from the desk").unwrap();
                granted = Some(waiting.phone_host_ref.clone());
                std::fs::write(out.join("granted.txt"), &waiting.fingerprint).unwrap();
            }
        }
        let desk = items::desk_items(&host).unwrap();
        for item in desk
            .iter()
            .filter(|item| item.item.direction == "from_phone")
            .skip(seen)
        {
            println!("from the phone: {:?}", item.text);
            std::fs::write(
                out.join("received.txt"),
                item.text.clone().unwrap_or_default(),
            )
            .unwrap();
        }
        seen = desk
            .iter()
            .filter(|item| item.item.direction == "from_phone")
            .count();
        if out.join("stop").exists() {
            break;
        }
    }
}

/// A Host with work for the simulator's app (run by hand, like
/// `a_host_for_the_simulator`): Windows of a real two-device Bridge, with a
/// Place, an existing Claude Code session there (continued as on macOS),
/// a second Place, a fixture Codex and the Mac able to ask it for a run. It
/// grants the first phone that enrolls.
/// Files in `MARIS_SIM_HOST`: it writes `pairing.txt`, `scan.txt` (what the
/// desk's QR code carries) and `granted.txt`;
/// creating `request` makes the Mac ask (then `requested.txt`); creating
/// `ask` makes subsequent Codex turns wait for approval;
/// MARIS_SIM_DUAL=1 with a fresh output directory adds mac/scan.txt for
/// the same phone to initiate a handoff from MacSample to Windows. `stop` ends it. It
/// prints the Agents' runs as they start.
///
/// MARIS_SIM_HOST=$TMPDIR/sim-host cargo test --bin pastey -- --ignored --nocapture a_working_host_for_the_simulator
///
/// It sends pushes too: run `tools/push-relay` with `--log-only` on
/// 127.0.0.1 and turn notifications on in the app with that address.
///
/// For a real phone add MARIS_SIM_REACH=network: the Host then runs the
/// desktop's carrier, reached through iroh's public relays or on the LAN.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn a_working_host_for_the_simulator() {
    use crate::native_agent::PairClaudeFixtureV1;
    use crate::room_control::runtime_pair_tests::{install_windows_codex, RuntimePairV1};
    let out = std::path::PathBuf::from(std::env::var("MARIS_SIM_HOST").expect("MARIS_SIM_HOST"));
    let minutes: u64 = std::env::var("MARIS_SIM_MINUTES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);
    std::fs::create_dir_all(&out).unwrap();
    for name in [
        "request",
        "ask",
        "send",
        "stop",
        "requested.txt",
        "granted.txt",
    ] {
        let _ = std::fs::remove_file(out.join(name));
    }
    let pair = RuntimePairV1::new().await;
    let codex = install_windows_codex(&pair);
    let host = pair.windows.runtime.clone();
    // As the app does at launch: ended runs leave the phone's Running now.
    crate::runs::start_listener(&host);
    let claude = PairClaudeFixtureV1::install(&mut host.native_agents.lock(), &codex.workspace);
    claude.existing_session();
    {
        let mut native = host.native_agents.lock();
        native.use_codex_for_test(&codex.program);
        native.read_claude_sessions_at_for_test(&claude.config());
        native.ask_claude_at_for_test(&claude.cli());
    }
    pair.windows_shares(&codex, true, true).await;
    // A file in the shared folder, so it can be handed off.
    std::fs::write(codex.workspace.join("README.md"), "# PasteySessionTest\n").unwrap();
    // Each device pinned as the other's Bridge peer, as pairing leaves them:
    // the phone then lists the Mac, for what it shares and for handoffs.
    let key = |runtime: &crate::host_runtime::HostRuntime| {
        let master_key = crate::config::master_key(&runtime.config.read()).unwrap();
        crate::device_identity::load_or_create(&runtime.paths, &master_key)
            .unwrap()
            .public_key()
    };
    let room = crate::room_control::runtime_pair_tests::ROOM;
    crate::storage::pin_bridge_peer(
        &host.paths,
        room,
        pair.mac.host_ref().as_str(),
        &key(&pair.mac.runtime),
    )
    .unwrap();
    crate::storage::pin_bridge_peer(
        &pair.mac.runtime.paths,
        room,
        pair.windows.host_ref().as_str(),
        &key(&host),
    )
    .unwrap();
    // A second Place, so the phone can start a run while the Mac's holds
    // the shared folder.
    let second = codex.workspace.parent().unwrap().join("Scratch");
    std::fs::create_dir_all(&second).unwrap();
    crate::places::remember(&host.paths, second.to_str().unwrap()).unwrap();
    crate::places::remember(&host.paths, codex.workspace.to_str().unwrap()).unwrap();
    // Pushes, as the app sends them, to the relay the phone turns on.
    crate::companion::push::start(&host);

    // MARIS_SIM_REACH=network: the carrier the desktop runs (iroh's public
    // relays and this machine's own addresses), so a real phone on any
    // network reaches it. Otherwise it is reached on loopback only.
    let (serving, card): (Arc<dyn Carrier>, CarrierCardV1) =
        if std::env::var("MARIS_SIM_REACH").as_deref() == Ok("network") {
            let master_key = crate::config::master_key(&host.config.read()).unwrap();
            let settings = crate::config::InternetConfig {
                enabled: true,
                relay_url: None,
            };
            let carrier = IrohCarrier::start(
                &host.paths,
                &master_key,
                &settings,
                crate::config::CarrierCongestionControl::default(),
                connectivity::inbound_sink(&host),
            )
            .await
            .unwrap();
            // The ticket names the home relay once the endpoint has one.
            for _ in 0..100 {
                if carrier.local_card().relay_url.is_some() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            let card = carrier.local_card();
            println!(
                "reachable at relay {:?} and {:?}",
                card.relay_url, card.direct_addrs
            );
            (carrier, card)
        } else {
            let iroh = IrohCarrier::start_local(connectivity::inbound_sink(&host))
                .await
                .unwrap();
            let card = CarrierCardV1 {
                direct_addrs: iroh.bound_addrs(),
                relay_url: None,
                ..iroh.local_card()
            };
            (iroh as Arc<dyn Carrier>, card)
        };
    connectivity::use_carrier(&host, move |_| serving);
    let pairing = open_companion_pairing(&host).unwrap();
    let mut ticket = parse_ticket(&pairing.ticket, &["iroh"]).unwrap();
    ticket.card = card;
    let text = maris_link::wire::encode_ticket(&ticket).unwrap();
    std::fs::write(
        out.join("pairing.txt"),
        format!("{text}\n{}\n", pairing.code),
    )
    .unwrap();
    std::fs::write(
        out.join("scan.txt"),
        maris_link::wire::encode_scan(&text, &pairing.code),
    )
    .unwrap();
    // Optional second phone entry on the same Bridge. Keep the peer local
    // and use only the installed fixture Agent on the receiving Windows side.
    let dual = std::env::var("MARIS_SIM_DUAL").as_deref() == Ok("1");
    let mut mac_granted = false;
    if dual {
        let mac = &pair.mac.runtime;
        let dir = out.join("mac");
        std::fs::create_dir(&dir).unwrap();
        let folder = pair.root.join("MacSample");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("README.md"), "Sample for return").unwrap();
        crate::places::remember(&mac.paths, folder.to_str().unwrap()).unwrap();
        crate::runs::start_listener(mac);
        let local = IrohCarrier::start_local(connectivity::inbound_sink(mac))
            .await
            .unwrap();
        let card = CarrierCardV1 {
            direct_addrs: local.bound_addrs(),
            relay_url: None,
            ..local.local_card()
        };
        connectivity::use_carrier(mac, move |_| local);
        let pairing = open_companion_pairing(mac).unwrap();
        let mut ticket = parse_ticket(&pairing.ticket, &["iroh"]).unwrap();
        ticket.card = card;
        let text = maris_link::wire::encode_ticket(&ticket).unwrap();
        std::fs::write(
            dir.join("scan.txt"),
            maris_link::wire::encode_scan(&text, &pairing.code),
        )
        .unwrap();
    }

    fn grant_first(
        host: &crate::host_runtime::HostRuntime,
        out: &std::path::Path,
        granted: &mut bool,
    ) {
        if !*granted {
            let waiting = host.companion.lock().pending_enrollments(storage::now_ts());
            if let Some(waiting) = waiting.first() {
                println!("granting test phone");
                host.companion
                    .lock()
                    .grant(
                        &host.paths,
                        &GrantCompanionV1 {
                            enrollment_id: waiting.enrollment_id.clone(),
                            expected_fingerprint: waiting.fingerprint.clone(),
                            step_up_policy: None,
                            lapse_days: None,
                            understood: true,
                        },
                        storage::now_ts(),
                    )
                    .unwrap();
                *granted = true;
                std::fs::write(out.join("granted.txt"), &waiting.fingerprint).unwrap();
            }
        }
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60);
    let mut granted = false;
    let (mut codex_runs, mut claude_runs) = (0, 0);
    let mut last_push_view = String::new();
    while std::time::Instant::now() < deadline && !out.join("stop").exists() {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        grant_first(&host, &out, &mut granted);
        if dual {
            grant_first(&pair.mac.runtime, &out.join("mac"), &mut mac_granted);
        }
        if out.join("request").exists() {
            let _ = std::fs::remove_file(out.join("request"));
            let scope = pair.mac_lists_shares().await.unwrap().scopes[0]
                .scope_ref
                .clone();
            let queued = pair.mac_continues(&scope).await.unwrap();
            pair.windows_review_appears(&queued.task_id).await;
            println!("the Mac asks: {}", queued.task_id);
            std::fs::write(out.join("requested.txt"), &queued.task_id).unwrap();
        }
        // `send`: the desk holds something for the phone, as Send to phone
        // does: the file the control names, or a line of text when empty.
        if out.join("send").exists() {
            let named = std::fs::read_to_string(out.join("send")).unwrap_or_default();
            let _ = std::fs::remove_file(out.join("send"));
            let phones = storage::list_companion_devices(&host.paths).unwrap_or_default();
            if let Some(phone) = phones.first() {
                let held = match named.trim() {
                    "" => items::hold_text(&host, &phone.phone_host_ref, "From the desk: hello."),
                    path => {
                        items::hold_file(&host, &phone.phone_host_ref, std::path::Path::new(path))
                    }
                };
                println!(
                    "the desk holds for the phone: {:?}",
                    held.map(|_| named.trim().to_owned())
                        .map_err(|error| error.message())
                );
            }
        }
        if out.join("ask").exists() {
            let _ = std::fs::remove_file(out.join("ask"));
            codex.asks_approval();
            println!("Codex's next turn waits for an approval");
        }
        // What the push sender sees, when it changes.
        let push_view = {
            let now = storage::now_ts();
            let targets = storage::companion_push_targets(&host.paths)
                .unwrap_or_default()
                .len();
            let open = storage::list_companion_devices(&host.paths)
                .unwrap_or_default()
                .iter()
                .any(|phone| {
                    host.companion
                        .lock()
                        .phone_session_open(&phone.phone_host_ref, now)
                });
            let waiting = crate::companion::attention::attention(&host, now)
                .items
                .len();
            format!("push targets {targets}, phone open {open}, attention {waiting}")
        };
        if push_view != last_push_view {
            println!("{push_view}");
            last_push_view = push_view;
        }
        for line in codex.turn_start_lines().into_iter().skip(codex_runs) {
            println!("codex turn: {}", line.chars().take(240).collect::<String>());
            codex_runs += 1;
        }
        for line in claude.runs().into_iter().skip(claude_runs) {
            println!("claude run: {}", line.chars().take(240).collect::<String>());
            claude_runs += 1;
        }
        let answers = codex.approval_answers();
        if !answers.is_empty() {
            std::fs::write(out.join("answers.txt"), answers.join("\n")).unwrap();
        }
    }
}
