#!/usr/bin/env bash
set -euo pipefail

OUTPUT_DIR="."
TARGET=""
NOTARY_PROFILE=""
SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    -o|--output)
      OUTPUT_DIR="$2"
      shift 2
      ;;
    --target)
      TARGET="$2"
      shift 2
      ;;
    --notarize)
      NOTARY_PROFILE="${2:?--notarize requires a notarytool keychain profile}"
      shift 2
      ;;
    -*)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
    *)
      OUTPUT_DIR="$1"
      shift
      ;;
  esac
done

if [[ -n "$NOTARY_PROFILE" && "$SIGNING_IDENTITY" == "-" ]]; then
  echo "Notarization requires APPLE_SIGNING_IDENTITY (Developer ID Application)." >&2
  exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(node -e "console.log(JSON.parse(require('fs').readFileSync('src-tauri/tauri.conf.json','utf8')).version)")"
PRODUCT_NAME="$(node -e "console.log(JSON.parse(require('fs').readFileSync('src-tauri/tauri.conf.json','utf8')).productName)")"
BUNDLE_ID="$(node -p "require('./src-tauri/tauri.conf.json').identifier")"
UI_VERSION="$(node -e "console.log(JSON.parse(require('fs').readFileSync('frontend/package.json','utf8')).version)")"
CRATE_VERSION="$(cargo metadata --manifest-path src-tauri/Cargo.toml --no-deps --format-version 1 --locked | node -e "const d=JSON.parse(require('fs').readFileSync(0,'utf8')); console.log(d.packages[0].version)")"

if [[ "$VERSION" != "$UI_VERSION" || "$VERSION" != "$CRATE_VERSION" ]]; then
  echo "Package versions disagree: tauri=$VERSION frontend=$UI_VERSION cargo=$CRATE_VERSION" >&2
  exit 1
fi

if [[ "${GITHUB_REF:-}" == refs/tags/* && "${GITHUB_REF}" != "refs/tags/v${VERSION}" ]]; then
  echo "Expected tag v${VERSION}, got ${GITHUB_REF}" >&2
  exit 1
fi

if [[ -z "$TARGET" ]]; then
  HOST_ARCH="$(uname -m)"
  if [[ "$HOST_ARCH" == "arm64" ]]; then
    TARGET="aarch64-apple-darwin"
  else
    TARGET="x86_64-apple-darwin"
  fi
fi

case "$TARGET" in
  aarch64-apple-darwin)
    DMG_ARCH="aarch64"
    ;;
  x86_64-apple-darwin)
    DMG_ARCH="x64"
    ;;
  *)
    DMG_ARCH="$TARGET"
    ;;
esac

export STACKDOCK_TARGET="$TARGET"

mkdir -p "$OUTPUT_DIR"
DEST="$(cd "$OUTPUT_DIR" && pwd)"

TAURI_BIN="./frontend/node_modules/.bin/tauri"
if [[ ! -x "$TAURI_BIN" ]]; then
  pnpm --dir frontend install --frozen-lockfile
fi

# Build the macOS .app bundle via Tauri, then package the DMG directly so CI and
# local builds never block on Finder AppleScript Automation prompts.
(
  # Only submit the final DMG to Apple, using the explicitly requested profile.
  unset APPLE_ID APPLE_API_KEY
  export APPLE_SIGNING_IDENTITY="$SIGNING_IDENTITY"
  "$TAURI_BIN" build --target "$TARGET" --bundles app -- --locked
)

APP_SRC="src-tauri/target/${TARGET}/release/bundle/macos/${PRODUCT_NAME}.app"
if [[ ! -d "$APP_SRC" ]]; then
  echo "Expected macOS app bundle at ${APP_SRC}" >&2
  exit 1
fi
codesign --verify --deep --strict --verbose=2 "$APP_SRC"
if [[ -n "$NOTARY_PROFILE" ]]; then
  codesign --verify -R='anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists' "$APP_SRC"
fi

DMG_NAME="${PRODUCT_NAME}_${VERSION}_${DMG_ARCH}.dmg"
NOTICES_NAME="THIRD_PARTY_NOTICES.txt"

TMP_BASE="${TMPDIR:-/tmp}"
TMP_BASE="${TMP_BASE%/}"
WORK_DIR="$(mktemp -d "${TMP_BASE}/stackdock-dmg-stage.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT
STAGE_DIR="$WORK_DIR/volume"
mkdir "$STAGE_DIR"
DMG_PATH="$WORK_DIR/$DMG_NAME"

cp -R "$APP_SRC" "${STAGE_DIR}/${PRODUCT_NAME}.app"
ln -s /Applications "${STAGE_DIR}/Applications"

if diskutil image --help >/dev/null 2>&1; then
  rm -f "$DMG_PATH"
  if ! DMG_OUT="$(diskutil image create from --format UDZO --volumeName "$PRODUCT_NAME" "$STAGE_DIR" "$DMG_PATH" 2>&1)"; then
    echo "$DMG_OUT" >&2
    exit 1
  fi
else
  hdiutil create \
    -volname "$PRODUCT_NAME" \
    -srcfolder "$STAGE_DIR" \
    -ov \
    -format UDZO \
    "$DMG_PATH" >/dev/null
fi

if [[ "$SIGNING_IDENTITY" == "-" ]]; then
  echo "Local ad hoc build. No Developer ID or Apple notarization."
  codesign --sign - --identifier "$BUNDLE_ID.dmg" "$DMG_PATH"
else
  codesign --sign "$SIGNING_IDENTITY" --timestamp --identifier "$BUNDLE_ID.dmg" "$DMG_PATH"
fi
codesign --verify --strict --verbose=2 "$DMG_PATH"

if [[ -n "$NOTARY_PROFILE" ]]; then
  xcrun notarytool submit "$DMG_PATH" --keychain-profile "$NOTARY_PROFILE" --wait
  xcrun stapler staple "$DMG_PATH"
  xcrun stapler validate "$DMG_PATH"
  codesign --verify --strict "$DMG_PATH"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG_PATH"
fi

mv -f "$DMG_PATH" "${DEST}/${DMG_NAME}"
cp -f "frontend/dist/THIRD_PARTY_NOTICES.txt" "${DEST}/${NOTICES_NAME}"

(
  cd "$DEST"
  shasum -a 256 "$DMG_NAME" "$NOTICES_NAME" > SHA256SUMS.txt
)

echo "Release files in ${DEST}:"
cat "${DEST}/SHA256SUMS.txt"
