//! Companion feasibility probe (docs/research/mobile-product-definition.md,
//! phase 0, spike S1): how long a phone takes from a cold start to its first
//! answer from a Host over iroh, the carrier the Companion link uses today.
//!
//! `listen` runs on the Host side and echoes. `dial` runs on the phone side
//! (built for `aarch64-apple-ios-sim` and started in the simulator with
//! `xcrun simctl spawn`, or for a device): for each run it binds a fresh
//! endpoint, as a phone does when the app opens, dials, opens a stream,
//! sends 32 bytes and waits for them back, then reports each step's time
//! and whether the path was direct or relayed.
//!
//!   companion-ios-probe listen
//!   companion-ios-probe dial <endpoint-id> <relay-url|-> [direct-addr...] [--runs N] [--relay-only]
//!
//! `--relay-only` leaves out the direct addresses, so the connection starts
//! on the relay (holepunching may still move it to a direct path later).

use std::{str::FromStr, time::Instant};

use anyhow::{bail, Context, Result};
use iroh::{endpoint::presets, Endpoint, EndpointAddr, PublicKey, RelayMode, RelayUrl};

const ALPN: &[u8] = b"maris/companion-probe/1";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("listen") => listen().await,
        Some("dial") => dial(&args[1..]).await,
        _ => bail!("usage: companion-ios-probe listen | dial <endpoint-id> <relay-url|-> [direct-addr...] [--runs N] [--relay-only]"),
    }
}

async fn endpoint() -> Result<Endpoint> {
    Endpoint::builder(presets::Minimal)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Default)
        .bind()
        .await
        .context("bind")
}

async fn listen() -> Result<()> {
    let endpoint = endpoint().await?;
    endpoint.online().await;
    let addr = endpoint.addr();
    let relay = addr.relay_urls().next().map(ToString::to_string).unwrap_or_else(|| "-".into());
    let direct: Vec<String> = addr.ip_addrs().map(ToString::to_string).collect();
    println!("LISTEN {} {} {}", endpoint.id(), relay, direct.join(" "));
    while let Some(incoming) = endpoint.accept().await {
        tokio::spawn(async move {
            let Ok(connection) = async { incoming.accept()?.await }.await else { return };
            while let Ok((mut send, mut recv)) = connection.accept_bi().await {
                let mut buf = [0u8; 32];
                if recv.read_exact(&mut buf).await.is_ok() {
                    let _ = send.write_all(&buf).await;
                    let _ = send.finish();
                }
            }
        });
    }
    Ok(())
}

async fn dial(args: &[String]) -> Result<()> {
    let id = PublicKey::from_str(args.first().context("endpoint id")?)?;
    let relay = args.get(1).context("relay url or -")?;
    let mut runs = 10usize;
    let mut relay_only = false;
    let mut direct = Vec::new();
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--runs" => runs = rest.next().context("--runs N")?.parse()?,
            "--relay-only" => relay_only = true,
            other => direct.push(other.parse::<std::net::SocketAddr>()?),
        }
    }
    let mut addr = EndpointAddr::new(id);
    if relay != "-" {
        addr = addr.with_relay_url(RelayUrl::from_str(relay)?);
    }
    if !relay_only {
        for socket in &direct {
            addr = addr.with_ip_addr(*socket);
        }
    }
    println!("run,bind_ms,connect_ms,first_echo_ms,total_ms,path,rtt_ms");
    for run in 1..=runs {
        let start = Instant::now();
        let endpoint = endpoint().await?;
        let bound = start.elapsed();
        let connection = match endpoint.connect(addr.clone(), ALPN).await {
            Ok(connection) => connection,
            Err(error) => {
                println!("{run},{:.0},error,,,,{error}", bound.as_secs_f64() * 1000.0);
                endpoint.close().await;
                continue;
            }
        };
        let connected = start.elapsed();
        let (mut send, mut recv) = connection.open_bi().await?;
        let ping = [run as u8; 32];
        send.write_all(&ping).await?;
        send.finish()?;
        let mut pong = [0u8; 32];
        recv.read_exact(&mut pong).await?;
        if pong != ping {
            bail!("echo mismatch");
        }
        let echoed = start.elapsed();
        let paths = connection.paths();
        let selected = paths.iter().find(|path| path.is_selected());
        let (kind, rtt) = match selected {
            Some(path) if path.is_ip() => ("direct", path.stats().rtt),
            Some(path) if path.is_relay() => ("relay", path.stats().rtt),
            Some(path) => ("other", path.stats().rtt),
            None => ("unknown", Default::default()),
        };
        println!(
            "{run},{:.0},{:.0},{:.0},{:.0},{kind},{:.1}",
            bound.as_secs_f64() * 1000.0,
            (connected - bound).as_secs_f64() * 1000.0,
            (echoed - connected).as_secs_f64() * 1000.0,
            echoed.as_secs_f64() * 1000.0,
            rtt.as_secs_f64() * 1000.0,
        );
        connection.close(0u32.into(), b"done");
        endpoint.close().await;
    }
    Ok(())
}
