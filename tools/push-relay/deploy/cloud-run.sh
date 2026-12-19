#!/usr/bin/env bash
# Runs the push relay on Google Cloud Run, at a fixed https://…run.app address.
#
#   deploy/cloud-run.sh setup PATH/TO/AuthKey_KEYID.p8   # once: APIs, secrets, access
#   deploy/cloud-run.sh deploy                            # build and roll out
#   deploy/cloud-run.sh url                               # print the address
#
# Needs gcloud, signed in, with a project whose billing is linked:
#   MARIS_GCP_PROJECT  the project id (required)
#   MARIS_GCP_REGION   default us-central1
#   APNS_KEY_ID, APNS_TEAM_ID, APNS_TOPIC  default to the Companion's
#
# The relay's secret and the APNs key live in Secret Manager and are mounted
# as files; the secret is made once and kept, since a new one makes every
# send capability the relay handed out unknown.
set -euo pipefail

PROJECT="${MARIS_GCP_PROJECT:?set MARIS_GCP_PROJECT to the Google Cloud project id}"
REGION="${MARIS_GCP_REGION:-us-central1}"
SERVICE=maris-push-relay
KEY_ID="${APNS_KEY_ID:-SM2S92LM52}"
TEAM_ID="${APNS_TEAM_ID:-8S9Y22L8AA}"
TOPIC="${APNS_TOPIC:-dev.localfirst.maris.companion}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
gc() { gcloud --project "$PROJECT" --quiet "$@"; }

setup() {
  local key="${1:?give the path to the APNs .p8 key}"
  gc services enable run.googleapis.com cloudbuild.googleapis.com artifactregistry.googleapis.com secretmanager.googleapis.com
  if ! gc secrets describe maris-relay-secret >/dev/null 2>&1; then
    (cd "$ROOT/tools/push-relay" && cargo run --quiet --release -- new-secret) \
      | gc secrets create maris-relay-secret --replication-policy automatic --data-file=-
  fi
  if gc secrets describe maris-apns-key >/dev/null 2>&1; then
    gc secrets versions add maris-apns-key --data-file="$key"
  else
    gc secrets create maris-apns-key --replication-policy automatic --data-file="$key"
  fi
  local number account
  number="$(gc projects describe "$PROJECT" --format='value(projectNumber)')"
  account="$number-compute@developer.gserviceaccount.com"
  for secret in maris-relay-secret maris-apns-key; do
    gc secrets add-iam-policy-binding "$secret" --member "serviceAccount:$account" --role roles/secretmanager.secretAccessor >/dev/null
  done
  # Source deploys build with the same account.
  for role in roles/cloudbuild.builds.builder roles/run.builder; do
    gc projects add-iam-policy-binding "$PROJECT" --member "serviceAccount:$account" --role "$role" --condition None >/dev/null || true
  done
  echo "set up $PROJECT"
}

deploy() {
  CONTEXT="$(mktemp -d)"
  trap 'rm -rf "$CONTEXT"' EXIT
  local context="$CONTEXT"
  for path in tools/push-relay src-tauri/crates/maris-companion src-tauri/crates/maris-link; do
    mkdir -p "$context/$path"
    rsync -a --exclude target --exclude deploy --exclude '*.secret' --exclude '*.p8' --exclude '*.log' --exclude .claude "$ROOT/$path/" "$context/$path/"
  done
  cp "$HERE/Dockerfile" "$context/Dockerfile"
  gc run deploy "$SERVICE" --source "$context" --region "$REGION" \
    --allow-unauthenticated --execution-environment gen1 --memory 256Mi --cpu 1 \
    --min-instances 0 --max-instances 2 --concurrency 80 --timeout 30 \
    --set-secrets "/secrets/relay/secret=maris-relay-secret:latest,/secrets/apns/key.p8=maris-apns-key:latest" \
    --args "serve,--listen,0.0.0.0:8080,--secret-file,/secrets/relay/secret,--apns-key,/secrets/apns/key.p8,--apns-key-id,$KEY_ID,--apns-team-id,$TEAM_ID,--apns-topic,$TOPIC"
  url
}

url() {
  local number
  number="$(gc projects describe "$PROJECT" --format='value(projectNumber)')"
  echo "https://$SERVICE-$number.$REGION.run.app"
}

case "${1:-}" in
  setup) shift; setup "$@" ;;
  deploy) deploy ;;
  url) url ;;
  *) sed -n '2,15p' "$0"; exit 2 ;;
esac
