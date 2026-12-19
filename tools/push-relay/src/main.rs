//! The Maris push relay (docs/research/mobile-product-definition.md §7.5).
//!
//!     push-relay new-secret
//!     push-relay serve --listen 127.0.0.1:8787 --secret-file relay.secret --log-only
//!     push-relay serve --listen 0.0.0.0:8787 --secret-file relay.secret \
//!         --apns-key AuthKey_ABC123.p8 --apns-key-id ABC123 --apns-team-id TEAM123 --apns-topic org.maris.app
//!
//! Put it behind TLS: a Host sends to a relay over `https://`, or over
//! `http://` only to its own machine. The secret seals the phones' tokens
//! into the send capabilities it hands out; a new secret makes every
//! capability unknown, and the phones register again.

mod apns;
mod relay;

use std::{net::SocketAddr, sync::Arc};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::rand::{SecureRandom, SystemRandom};

fn usage() -> ! {
    eprintln!(
        "usage:\n  push-relay new-secret\n  push-relay serve --listen ADDR --secret-file PATH \
         (--log-only | --apns-key PATH --apns-key-id ID --apns-team-id ID --apns-topic BUNDLE_ID)"
    );
    std::process::exit(2)
}

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1)).cloned()
}

fn read_secret(path: &str) -> Result<[u8; 32], String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    STANDARD
        .decode(text.trim())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| format!("{path} does not hold a secret from `push-relay new-secret`"))
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("new-secret") => {
            let mut secret = [0u8; 32];
            SystemRandom::new().fill(&mut secret).expect("system randomness");
            println!("{}", STANDARD.encode(secret));
        }
        Some("serve") => {
            if let Err(problem) = serve(&args).await {
                eprintln!("push-relay: {problem}");
                std::process::exit(1);
            }
        }
        _ => usage(),
    }
}

async fn serve(args: &[String]) -> Result<(), String> {
    let listen: SocketAddr = option(args, "--listen").unwrap_or_else(|| usage()).parse().map_err(|_| "--listen is not an address")?;
    let secret = read_secret(&option(args, "--secret-file").unwrap_or_else(|| usage()))?;
    let delivery = if args.iter().any(|arg| arg == "--log-only") {
        relay::DeliveryV1::Log
    } else {
        let key_path = option(args, "--apns-key").unwrap_or_else(|| usage());
        let pem = std::fs::read_to_string(&key_path).map_err(|error| format!("cannot read {key_path}: {error}"))?;
        relay::DeliveryV1::Apns(apns::ApnsV1::new(
            &pem,
            &option(args, "--apns-key-id").unwrap_or_else(|| usage()),
            &option(args, "--apns-team-id").unwrap_or_else(|| usage()),
            &option(args, "--apns-topic").unwrap_or_else(|| usage()),
        )?)
    };
    let router = relay::router(Arc::new(relay::RelayV1::new(secret, delivery)));
    let listener = tokio::net::TcpListener::bind(listen).await.map_err(|error| format!("cannot listen on {listen}: {error}"))?;
    println!("listening on {listen}");
    axum::serve(listener, router)
        .with_graceful_shutdown(stopped())
        .await
        .map_err(|error| error.to_string())
}

/// Ctrl-C, or SIGTERM from a host such as Cloud Run that stops instances.
async fn stopped() {
    #[cfg(unix)]
    {
        let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
