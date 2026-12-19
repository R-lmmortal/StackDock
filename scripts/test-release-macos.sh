#!/usr/bin/env bash
set -euo pipefail

OUTPUT_DIR="."
TEST_APP=false
REQUIRE_NOTARIZED=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    -o|--output)
      OUTPUT_DIR="$2"
      shift 2
      ;;
    --test-app)
      TEST_APP=true
      shift
      ;;
    --require-notarized)
      REQUIRE_NOTARIZED=true
      shift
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

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$(cd "$OUTPUT_DIR" && pwd)"
VERSION="$(node -e "console.log(JSON.parse(require('fs').readFileSync('${ROOT_DIR}/src-tauri/tauri.conf.json','utf8')).version)")"
PRODUCT_NAME="$(node -e "console.log(JSON.parse(require('fs').readFileSync('${ROOT_DIR}/src-tauri/tauri.conf.json','utf8')).productName)")"

SUM_PATH="${DEST}/SHA256SUMS.txt"
if [[ ! -f "$SUM_PATH" ]]; then
  echo "Missing ${SUM_PATH}" >&2
  exit 1
fi

if LC_ALL=C grep -q $'\r' "$SUM_PATH"; then
  echo "SHA256SUMS.txt must use LF line endings" >&2
  exit 1
fi

DMG_NAME="$(awk '$2 ~ /[.]dmg$/ {print $2}' "$SUM_PATH")"
DMG_PATH="$DEST/$DMG_NAME"
if [[ "$DMG_NAME" != "${PRODUCT_NAME}_${VERSION}_"*.dmg || "$DMG_NAME" == */* || ! -f "$DMG_PATH" ]]; then
  echo "Expected one checksummed DMG for ${PRODUCT_NAME} ${VERSION} in ${DEST}" >&2
  exit 1
fi

(
  cd "$DEST"
  shasum -a 256 -c SHA256SUMS.txt
)

NOTICES_PATH="${DEST}/THIRD_PARTY_NOTICES.txt"
for required in "SIL OPEN FONT LICENSE" "npm react@" "Cargo tauri@" "npm geist@" "Mozilla Public License"; do
  if ! grep -Fq "$required" "$NOTICES_PATH"; then
    echo "Missing required notice: ${required}" >&2
    exit 1
  fi
done
echo "Release checksums and notices verified."

codesign --verify --strict --verbose=2 "$DMG_PATH"
hdiutil verify "$DMG_PATH" >/dev/null
if [[ "$REQUIRE_NOTARIZED" == true ]]; then
  xcrun stapler validate "$DMG_PATH"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG_PATH"
fi

TMP_BASE="${TMPDIR:-/tmp}"
TMP_BASE="${TMP_BASE%/}"
MOUNT_DIR="$(mktemp -d "${TMP_BASE}/stackdock-dmg.XXXXXX")"
DATA_DIR="$(mktemp -d "${TMP_BASE}/stackdock-data.XXXXXX")"
APP_PID=""
ATTACH_DEV=""

cleanup() {
  set +e
  if [[ -n "$APP_PID" ]] && kill -0 "$APP_PID" 2>/dev/null; then
    kill -9 "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
  fi
  for _ in 1 2 3; do
    if [[ "$ATTACH_DEV" == /dev/* ]]; then
      if diskutil eject "$ATTACH_DEV" >/dev/null 2>&1; then
        break
      fi
      diskutil unmount force "$MOUNT_DIR" >/dev/null 2>&1 || true
      if diskutil eject "$ATTACH_DEV" >/dev/null 2>&1; then
        break
      fi
    elif diskutil eject "$MOUNT_DIR" >/dev/null 2>&1 || hdiutil detach "$MOUNT_DIR" -force >/dev/null 2>&1; then
      break
    fi
    sleep 0.3
  done
  rmdir "$MOUNT_DIR" 2>/dev/null || true
  rm -rf "$DATA_DIR"
}
trap cleanup EXIT

if diskutil image --help >/dev/null 2>&1; then
  ATTACH_OUT="$(diskutil image attach --nobrowse --readOnly --mountPoint "$MOUNT_DIR" "$DMG_PATH")"
  ATTACH_DEV="$(printf '%s\n' "$ATTACH_OUT" | awk 'NR == 1 { print $1 }')"
else
  hdiutil attach "$DMG_PATH" -nobrowse -readonly -mountpoint "$MOUNT_DIR" >/dev/null
fi
APP_BUNDLE="${MOUNT_DIR}/${PRODUCT_NAME}.app"
APP_BIN="${APP_BUNDLE}/Contents/MacOS/stackdock"

if [[ ! -d "$APP_BUNDLE" || ! -x "$APP_BIN" ]]; then
  echo "Invalid macOS app bundle inside DMG: ${APP_BUNDLE}" >&2
  exit 1
fi

if [[ ! -f "${APP_BUNDLE}/Contents/Resources/icon.icns" ]]; then
  echo "Missing icon.icns inside app bundle" >&2
  exit 1
fi

echo "Verified DMG bundle layout: ${APP_BUNDLE}"
file "$APP_BIN"
codesign --verify --deep --strict --verbose=2 "$APP_BUNDLE"
if [[ "$REQUIRE_NOTARIZED" == true ]]; then
  spctl --assess --type execute --verbose=2 "$APP_BUNDLE"
else
  echo "Signature integrity verified. Use --require-notarized to check Apple notarization and Gatekeeper."
fi

if [[ "$TEST_APP" != true ]]; then
  exit 0
fi

STACKDOCK_DATA_DIR="$DATA_DIR" "$APP_BIN" --minimized >/dev/null 2>&1 &
APP_PID=$!

for _ in $(seq 1 60); do
  if ! kill -0 "$APP_PID" 2>/dev/null; then
    echo "StackDock exited unexpectedly during startup" >&2
    exit 1
  fi
  if [[ -f "${DATA_DIR}/data.db" ]]; then
    sleep 1
    if ! kill -0 "$APP_PID" 2>/dev/null; then
      echo "StackDock exited shortly after creating SQLite database" >&2
      exit 1
    fi
    echo "Verified SQLite and macOS headless tray startup: ${APP_BIN}"
    exit 0
  fi
  sleep 0.5
done

echo "StackDock startup timed out waiting for data.db" >&2
exit 1
