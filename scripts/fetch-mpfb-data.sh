#!/usr/bin/env bash
# Download the pinned MPFB 2.0.18 Blender extension and unpack only its data/ tree.
# The extension itself is GPL-3.0-or-later; it is fetched at setup time and is
# not redistributed by this repository.
#
#   scripts/fetch-mpfb-data.sh [destination]     default: .vendor/mpfb
#
# Works on Linux, macOS and Git Bash. PowerShell: scripts/fetch-mpfb-data.ps1.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
DEST=${1:-"$ROOT/.vendor/mpfb"}
MANIFEST="$ROOT/docs/asset-restoration-manifests/mpfb-data.sha256"
SHA='c075b3e9b94b8e5556a5f03f4653602d02ea306de08126e8f55ed6dee28a2dad'
URL="https://extensions.blender.org/download/sha256:$SHA/add-on-mpfb-v2.0.18.zip?repository=%2Fapi%2Fv1%2Fextensions%2F&blender_version_min=4.2.0"

if command -v sha256sum >/dev/null; then
  sha256() { sha256sum "$@"; }
elif command -v shasum >/dev/null; then # macOS
  sha256() { shasum -a 256 "$@"; }
else
  echo "sha256sum or shasum is required" >&2; exit 1
fi

# Check every file listed in the manifest, whatever its line endings.
verify_tree() {
  local out
  if ! out=$(cd "$1" && tr -d '\r' <"$MANIFEST" | sha256 -c - 2>&1); then
    printf '%s\n' "$out" | grep -v ': OK$' | head -n 10 >&2 || true
    return 1
  fi
}

mkdir -p "$DEST"
DEST=$(cd "$DEST" && pwd)
if [ -e "$DEST/data" ]; then
  if verify_tree "$DEST/data"; then
    echo "MPFB data already present and verified: $DEST/data"
    exit 0
  fi
  echo "$DEST/data is incomplete or modified. Delete it and run this script again." >&2
  exit 1
fi
for tool in curl unzip; do
  command -v "$tool" >/dev/null || { echo "$tool is required" >&2; exit 1; }
done

# Work beside the destination so the final move is a rename.
TMP=$(mktemp -d "$DEST/.fetch.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
echo "Downloading MPFB 2.0.18 (about 46 MB)..."
curl -fL --retry 3 "$URL" -o "$TMP/mpfb.zip"
ACTUAL=$(sha256 <"$TMP/mpfb.zip" | cut -d' ' -f1)
if [ "$ACTUAL" != "$SHA" ]; then
  echo "Checksum mismatch: expected $SHA, got $ACTUAL" >&2
  exit 1
fi
# Unpack everything: unzip builds disagree on whether '*' in a pattern matches '/'.
mkdir "$TMP/unpacked"
unzip -q "$TMP/mpfb.zip" -d "$TMP/unpacked"
verify_tree "$TMP/unpacked/data" || { echo "Unpacked data does not match $MANIFEST" >&2; exit 1; }
mv "$TMP/unpacked/data" "$DEST/data"
echo "MPFB data ready and verified: $DEST/data"
echo "Set CHARACTER_STUDIO_MPFB_DATA=$DEST/data or use scripts/run-studio.sh."
