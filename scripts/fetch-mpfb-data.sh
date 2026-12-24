#!/usr/bin/env bash
# Download the pinned MPFB 2.0.18 Blender extension and unpack only its data/ tree.
# The extension itself is GPL-3.0-or-later; it is fetched at setup time and is
# not redistributed by this repository.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
DEST=${1:-"$ROOT/.vendor/mpfb"}
URL='https://extensions.blender.org/download/sha256:c075b3e9b94b8e5556a5f03f4653602d02ea306de08126e8f55ed6dee28a2dad/add-on-mpfb-v2.0.18.zip?repository=%2Fapi%2Fv1%2Fextensions%2F&blender_version_min=4.2.0'
SHA='c075b3e9b94b8e5556a5f03f4653602d02ea306de08126e8f55ed6dee28a2dad'

if [ -f "$DEST/data/3dobjs/base.obj" ]; then
  echo "MPFB data already present: $DEST/data"
  exit 0
fi
command -v curl >/dev/null || { echo "curl is required" >&2; exit 1; }
command -v unzip >/dev/null || { echo "unzip is required" >&2; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
echo "Downloading MPFB 2.0.18 (about 46 MB)..."
curl -fL "$URL" -o "$TMP/mpfb.zip"
echo "$SHA  $TMP/mpfb.zip" | sha256sum -c -
mkdir -p "$DEST"
unzip -q "$TMP/mpfb.zip" 'data/**' -d "$DEST"
test -f "$DEST/data/3dobjs/base.obj"
echo "MPFB data ready: $DEST/data"
echo "Set CHARACTER_STUDIO_MPFB_DATA=$DEST/data or use scripts/run-studio.sh."
