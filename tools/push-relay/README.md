# Maris push relay

The relay lets a Maris Host wake a Companion phone that is closed. It forwards a notice the Host sealed for the phone to Apple Push Notification service. It is stateless: it keeps no record of phones, Hosts or notices, it cannot read a notice, and it decides nothing. The design is in [`docs/research/mobile-product-definition.md`](../../docs/research/mobile-product-definition.md) §7.5.

Nothing requires it. The Companion app works without push and refreshes whenever it opens. A Host's own notify program, such as a self-hosted ntfy, remains a separate channel.

## Use your own relay

The iOS Companion defaults to the publisher's Google Cloud Run service when you turn on notifications. To use your own, deploy the service below over HTTPS with APNs credentials authorized for the installed app's bundle ID. If you use your own Apple team, sign a matching Companion build. A different relay URL alone cannot authorize delivery to the publisher's TestFlight app.

On the phone, open **Notifications → Use another relay**, enter the HTTPS base URL without a versioned path, then choose **Turn on** or **Use this relay**. Unlock any computers still waiting for the new configuration. See [what the relay can see](../../docs/security-model.md#companion-push).

## How it works

1. **Register.** The phone registers its APNs token with `POST /v1/register` and gets back a *send capability*: the token sealed under this relay's secret.
2. **Turn on.** The phone gives each Host it is the Companion of the relay's address, that capability, and a notification key known only to the phone and that Host.
3. **Send.** The Host seals each notice under that key and sends it with `POST /v1/send`. The relay opens the capability and sends APNs an alert with `mutable-content`. The alert carries the sealed notice. The app's notification service extension opens the notice on the phone and shows, for example, "Codex waits for your approval in scheduler · Mac".
4. **Token gone.** If APNs no longer knows the token, the relay answers `gone`, and the Host stops sending to that phone.

The relay logs registration and delivery status, such as `send status=sent platform=apns`. It never logs a token, a capability or a notice.

## Run it

```bash
cargo run --release -- new-secret > relay.secret
```

To try a Host against the relay without Apple keys, use log-only mode. It prints one line per notice and delivers nothing:

```bash
cargo run --release -- serve --listen 127.0.0.1:8787 --secret-file relay.secret --log-only
```

With the publisher's APNs key (Apple Developer Program):

```bash
cargo run --release -- serve --listen 0.0.0.0:8787 --secret-file relay.secret --apns-key AuthKey_KEYID.p8 --apns-key-id KEYID --apns-team-id TEAMID --apns-topic BUNDLE_ID
```

On Google Cloud Run, which gives it a fixed `https://…run.app` address and restarts it on failure (needs `gcloud`, signed in, and a project with billing linked; the relay fits in the free tier):

```bash
# Override the publisher defaults for your own app and key.
export APNS_KEY_ID=KEYID APNS_TEAM_ID=TEAMID APNS_TOPIC=BUNDLE_ID
MARIS_GCP_PROJECT=my-project deploy/cloud-run.sh setup AuthKey_KEYID.p8   # once
MARIS_GCP_PROJECT=my-project deploy/cloud-run.sh deploy
```

`setup` makes the relay's secret once and keeps it in Secret Manager with the APNs key; `deploy` builds the image with Cloud Build and mounts both as files.

- **TLS.** Put the relay behind TLS. A Host sends only to an `https://` relay, or to `http://` on its own machine.
- **New secret.** A new secret makes every capability unknown; phones then register again.
- **Platforms.** Only APNs is supported so far. FCM and UnifiedPush come with the Android app.
