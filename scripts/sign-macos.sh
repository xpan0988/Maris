#!/bin/bash
# Sign the audited, single-executable desktop bundle. Never modify the input app.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
die() { echo "$*" >&2; exit 1; }

[[ ${APPLE_TEAM_ID:-} =~ ^[A-Z0-9]{10}$ ]] || die "Set APPLE_TEAM_ID to the ten-character Developer ID team."
if [[ ${GITHUB_ACTIONS:-} == true ]]; then
  : "${APPLE_CERTIFICATE:?Missing base64 Developer ID Application PKCS#12}"
  : "${APPLE_CERTIFICATE_PASSWORD:?Missing PKCS#12 password}"
  : "${APPLE_ID:?Missing Apple Account}"
  : "${APPLE_PASSWORD:?Missing app-specific password}"
fi
# Only the keychain setup commands need these values.
export -n APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_ID APPLE_PASSWORD
[[ $(uname -s) == Darwin ]] || die "Signing requires macOS."
bundle=src-tauri/target/release/bundle
input=$bundle/macos/Maris.app
plist=$input/Contents/Info.plist
version=$(node -p 'require("./package.json").version')
[[ $(plutil -extract CFBundleIdentifier raw "$plist") == dev.localfirst.pastey ]] || die "Unexpected bundle identifier."
[[ $(plutil -extract CFBundleShortVersionString raw "$plist") == "$version" ]] || die "Unexpected app version."
[[ $(plutil -extract CFBundleExecutable raw "$plist") == pastey ]] || die "Unexpected executable."
[[ $(lipo -archs "$input/Contents/MacOS/pastey") == arm64 ]] || die "Expected Apple Silicon."
[[ ! -L "$input" && -z $(find "$input" -type l -print -quit) ]] || die "Unexpected symlink in Maris.app."

work=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/maris-sign.XXXXXXXX")
keychain="$work/signing.keychain-db"
original_keychains=()
cleanup() {
  if (( ${#original_keychains[@]} )); then
    security list-keychains -d user -s "${original_keychains[@]}" || echo "Failed to restore keychain search list" >&2
  fi
  if [[ -f "$keychain" ]]; then security delete-keychain "$keychain" || true; fi
  rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 1' INT TERM
profile=(--keychain-profile Maris-notary)
signing=(codesign --force --timestamp)
if [[ ${GITHUB_ACTIONS:-} == true ]]; then
  pass=$(openssl rand -hex 32)
  # codesign resolves the identity through the user search list on hosted Macs.
  security list-keychains -d user > "$work/search-list"
  while IFS= read -r path; do
    [[ -z "$path" ]] || original_keychains+=("$path")
  done < <(sed -E 's/^[[:space:]]*"//; s/"$//' "$work/search-list")
  (( ${#original_keychains[@]} )) || die "Missing runner keychain search list."
  security create-keychain -p "$pass" "$keychain"
  security list-keychains -d user -s "$keychain" "${original_keychains[@]}"
  security set-keychain-settings -lut 21600 "$keychain"
  security unlock-keychain -p "$pass" "$keychain"
  printf '%s' "$APPLE_CERTIFICATE" | base64 -D > "$work/cert.p12"
  security import "$work/cert.p12" -f pkcs12 -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
  rm "$work/cert.p12"
  security set-key-partition-list -S apple-tool:,apple: -s -k "$pass" "$keychain" >/dev/null
  profile+=(--keychain "$keychain")
  xcrun notarytool store-credentials Maris-notary --keychain "$keychain" \
    --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_PASSWORD"
  unset pass APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_ID APPLE_PASSWORD
  identities=$(security find-identity -v -p codesigning "$keychain")
else
  identities=$(security find-identity -v -p codesigning)
fi
identity=$(printf '%s\n' "$identities" | awk -v team="($APPLE_TEAM_ID)" '/"Developer ID Application: / && index($0,team) {print $2}')
[[ $identity =~ ^[A-Fa-f0-9]{40}$ ]] || die "Expected one valid Developer ID Application identity for this team."

sign() {
  local target=$1
  shift
  "${signing[@]}" --sign "$identity" "$@" "$target"
  codesign --verify --strict --verbose=2 "$target"
  codesign -dv --verbose=4 "$target" 2>&1 | grep -Fx "TeamIdentifier=$APPLE_TEAM_ID"
}
notarize() {
  local archive=$1 target=$2
  xcrun notarytool submit "$archive" "${profile[@]}" --wait --timeout 150m --output-format plist > "$work/submission.plist"
  plutil -extract id raw "$work/submission.plist"
  [[ $(plutil -extract status raw "$work/submission.plist") == Accepted ]] || die "Apple did not accept $archive."
  xcrun stapler staple "$target"
  xcrun stapler validate "$target"
}

app="$work/image/Maris.app"
mkdir "$work/image"
ditto "$input" "$app"
sign "$app" --options runtime
ditto -c -k --keepParent "$app" "$work/Maris.zip"
notarize "$work/Maris.zip" "$app"
codesign --verify --deep --strict "$app"
spctl --assess --type execute --verbose=2 "$app"

ln -s /Applications "$work/image/Applications"
dmg="$work/Maris.dmg"
hdiutil create -volname Maris -srcfolder "$work/image" -format UDZO -fs HFS+ "$dmg"
sign "$dmg"
notarize "$dmg" "$dmg"
codesign --verify --strict "$dmg"
spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
hdiutil verify "$dmg"
mkdir -p "$bundle/dmg"
mv "$dmg" "$bundle/dmg/Maris_${version}_aarch64.dmg"
